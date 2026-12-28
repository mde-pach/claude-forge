//! The SDK's tool port over this crate: a pack code's [`ToolCall`] bound to the tool it declared,
//! as the run resolved it, run through the one [`ToolRunner`], and its output read by the operation's `findings`. The
//! files it `prepares` and its copies are carried out here; which files, directories and base the operation gets, and
//! which codes it asks for, is the pack code's (it names them in the call).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_packs::ids::OpName;
use forge_packs::model::tool_release::falls_under;
use forge_sdk::SdkError;
use forge_sdk::action::UnitRequest;
use forge_sdk::error::Slot;
use forge_sdk::tools::{Passed, RunDir, ToolAnswer, ToolCall, ToolFinding, Tools};

use crate::ops::{BoundOp, Copies, OpCall, OpInputs, bind_resolved};
use crate::read::{Hit, ReadContext, ReadOutcome};
use crate::resolve::ResolvedTool;
use crate::run_files::{lay, prepared};
use crate::runner::ToolRunner;
use forge_packs::Catalog;

/// The tools of one call of pack code: its request's, with the resolutions of the tools its code entry declared.
#[derive(Debug)]
pub struct PackTools<'w> {
    /// What the call was asked: its unit, data, time and directory.
    req: &'w UnitRequest,
    catalog: &'w Catalog,
    runner: ToolRunner<'w>,
    resolved: BTreeMap<ToolId, ResolvedTool>,
    /// When the call began: its request's time left counts from here.
    started: Instant,
}

impl<'w> PackTools<'w> {
    /// The port of the call `req`, over `catalog` and `runner`, for the tools `resolved` (by the id the code entry
    /// names), made when the call begins.
    pub fn new(
        req: &'w UnitRequest,
        catalog: &'w Catalog,
        runner: ToolRunner<'w>,
        resolved: impl IntoIterator<Item = ResolvedTool>,
    ) -> PackTools<'w> {
        let resolved = resolved.into_iter().map(|r| (r.requested.clone(), r)).collect();
        PackTools { req, catalog, runner, resolved, started: Instant::now() }
    }
}

impl Tools for PackTools<'_> {
    #[expect(clippy::disallowed_methods, reason = "the operation pack code asks for by name")]
    fn call(&self, call: &ToolCall) -> Result<ToolAnswer, SdkError> {
        let undeclared = || SdkError::Undeclared { slot: Slot::Tool, name: call.tool.clone() };
        // an unavailable tool is the request's to say (`ToolUnavailable`)
        self.req.tool(&call.tool)?;
        let id = ToolId::parse(&call.tool).map_err(|_| undeclared())?;
        let resolved = self.resolved.get(&id).cloned().ok_or_else(undeclared)?;
        let Ok(op) = OpName::parse(&call.op) else {
            return Err(failure(format!("{} has no operation {:?}", call.tool, call.op)));
        };
        match bind_resolved(self.catalog, resolved, &OpCall { tool: id, op: op.clone(), args: call.args.clone() }) {
            Ok(bound) => self.run(call, &bound, &op),
            Err(refusal) => Err(SdkError::ToolUnavailable(refusal.note())),
        }
    }
}

impl PackTools<'_> {
    /// Runs a call bound to its tool's operation `op`, and reads its output.
    fn run(&self, call: &ToolCall, bound: &BoundOp, op: &OpName) -> Result<ToolAnswer, SdkError> {
        let req = self.req;
        let tool = bound.resolved().tool.clone();
        let decl = bound.decl();
        let work = req.tmp.join(format!("{tool}-{op}"));
        lay(&work, &prepared((bound.spec(), decl), &call.codes, (&req.root, &req.unit)))?;
        // paths are read relative to the unit (or the call's own tree), so findings come out unit-relative
        let (run_dir, read_root, read_dir) = match &call.dir {
            RunDir::Unit(d) => (req.unit_dir().join(d), req.unit_dir(), Some(d.as_str()).filter(|d| !d.is_empty())),
            RunDir::Own(p) => (p.clone(), p.clone(), None),
        };
        let copies = work.join("copies");
        let hiding = decl.copies.as_ref().filter(|c| !c.hide.is_empty());
        let dir = copies.join(read_dir.unwrap_or_default());
        let hiding = hiding.map(|c| Copies { hide: c.hide.clone(), dir });
        let inputs = OpInputs {
            files: call.files.clone(),
            base: call.base.as_ref().map(|b| b.display().to_string()),
            scratch: Some(work.clone()),
            cwd: Some(run_dir),
            // the action's time left (08.54): a call is stopped when the action's would be
            timeout: Duration::from_millis(req.timeout_ms).saturating_sub(self.started.elapsed()),
            unit: Some(req.unit.clone()),
            copies: hiding,
            ..OpInputs::default()
        };
        let out = bound.run(&self.runner, &inputs).output().map_err(SdkError::ToolUnavailable)?;
        let reason = || bound.spec().failure(&out.stdout, &out.stderr);
        let Some(findings) = &decl.findings else {
            let reason = reason();
            return Ok(ToolAnswer::Passed(Passed { exit: out.code(), stdout: out.stdout, stderr: out.stderr, reason }));
        };
        // the base copies the call gives stand at their own paths too (06.77)
        let copy_dirs: Vec<_> = std::iter::once(copies).chain(call.base.clone()).collect();
        let ctx = ReadContext {
            copies: &copy_dirs,
            scratch: Some(&work),
            dir: read_dir,
            file: call.files.first().filter(|_| decl.takes_a_file()).map(String::as_str),
            ..ReadContext::of(bound, &read_root)
        };
        let hits = match crate::read::read(findings, &out, &ctx) {
            ReadOutcome::Hits(h, None) => h,
            ReadOutcome::Unread => return Err(failure(format!("not checked: {tool} failed ({})", reason()))),
            ReadOutcome::Hits(_, Some(note)) | ReadOutcome::Skipped(note) => {
                return Err(SdkError::ToolUnavailable(note));
            }
        };
        // what a run that was told its codes finds is of them, whatever it calls them (06.173)
        let asked = |h: &Hit| {
            let named = |code: &String| call.codes.iter().any(|group| falls_under(code, group));
            call.codes.is_empty() || decl.is_told_codes() || h.unread || h.code.as_ref().is_some_and(named)
        };
        let found = hits
            .into_iter()
            .filter(asked)
            .map(|h| ToolFinding {
                file: h.path,
                line: h.line,
                column: h.column,
                code: h.code,
                message: h.message,
                unread: h.unread,
                severity: h.severity,
                fields: h.fields,
            })
            .collect();
        Ok(ToolAnswer::Read(found))
    }
}

/// A call Forge itself cannot make: its `forge-failure` note.
fn failure(why: String) -> SdkError {
    SdkError::ToolUnavailable(Note::new(NoteKind::ForgeFailure, why))
}

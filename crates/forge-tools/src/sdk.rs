//! The SDK's tool port (resolution 106) over this crate: a pack code's [`ToolCall`] bound to the tool it declared,
//! as the run resolved it, run through the one [`ToolRunner`], and its output read by the operation's reader. What
//! the reader writes for the run (`writes`), its copies (`copies.neutralise`) and its `keep` are carried out here;
//! which files, directories and base the operation gets is the pack code's (it names them in the call).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind, Severity};
use forge_packs::ids::OpName;
use forge_sdk::SdkError;
use forge_sdk::action::{self as sdk, ActionRequest};
use forge_sdk::error::Slot;
use forge_sdk::tools::{Passed, RunDir, ToolAnswer, ToolCall, ToolFinding, Tools};

use crate::ops::{OpCall, OpInputs, OpOutcome, bind_resolved};
use crate::read::{ReadContext, ReadOutcome, ReaderSpec, ReportFile, WrittenFrom};
use crate::resolve::ResolvedTool;
use crate::runner::ToolRunner;
use crate::spec::ToolSpecs;

/// The tools of one action call: the run's resolutions of the tools its code entry declared.
#[derive(Debug)]
pub struct PackTools<'w> {
    specs: &'w ToolSpecs,
    runner: ToolRunner<'w>,
    resolved: BTreeMap<ToolId, ResolvedTool>,
}

impl<'w> PackTools<'w> {
    /// The port over `specs` and `runner`, for the tools `resolved` (by the id the code entry names).
    pub fn new(
        specs: &'w ToolSpecs,
        runner: ToolRunner<'w>,
        resolved: impl IntoIterator<Item = ResolvedTool>,
    ) -> PackTools<'w> {
        PackTools {
            specs,
            runner,
            resolved: resolved
                .into_iter()
                .map(|r| (r.requested.clone(), r))
                .collect(),
        }
    }
}

impl Tools for PackTools<'_> {
    fn call(&self, req: &ActionRequest, call: &ToolCall) -> Result<ToolAnswer, SdkError> {
        let undeclared = || SdkError::Undeclared {
            slot: Slot::Tool,
            name: call.tool.clone(),
        };
        // an unavailable tool is the request's to say (`ToolUnavailable`)
        req.tool(&call.tool)?;
        let id = ToolId::parse(&call.tool).map_err(|_| undeclared())?;
        let resolved = self.resolved.get(&id).cloned().ok_or_else(undeclared)?;
        let Ok(op) = OpName::parse(&call.op) else {
            return Ok(ToolAnswer::Skipped(sdk_note(&Note::new(
                NoteKind::ForgeFailure,
                format!("{} has no operation {:?}", call.tool, call.op),
            ))));
        };
        // a reader that takes its arguments as codes (`args: codes`) is given the call's codes (06.39)
        let codes_reader = self
            .specs
            .get(&resolved.tool)
            .and_then(|s| s.readers.get(&op))
            .is_some_and(|r| r.args == crate::read::ArgsFrom::Codes);
        let args = if codes_reader && call.args.is_empty() {
            call.codes.clone()
        } else {
            call.args.clone()
        };
        let bound = match bind_resolved(
            self.specs,
            resolved,
            &OpCall {
                tool: id,
                op: op.clone(),
                args,
            },
        ) {
            Ok(b) => b,
            Err(refusal) => return Ok(ToolAnswer::Skipped(sdk_note(&refusal.note()))),
        };
        let tool = bound.resolved().tool.clone();
        let reader = bound.spec().readers.get(&op).cloned();
        let work = req.tmp.join(format!("{tool}-{op}"));
        make_dir(&work)?;
        // paths are read relative to the unit (or the call's own tree), so findings come out unit-relative
        let (run_dir, read_root, read_dir) = match &call.dir {
            RunDir::Unit(d) => (
                req.unit_dir().join(d),
                req.unit_dir(),
                Some(d.as_str()).filter(|d| !d.is_empty()),
            ),
            RunDir::Own(p) => (p.clone(), p.clone(), None),
        };
        let mut placeholders = BTreeMap::from([("scratch".to_owned(), work.display().to_string())]);
        let mut files = call.files.clone();
        let copies = work.join("copies");
        if let Some(r) = &reader {
            if let Some(why) = write_files(req, r, call, &work, &mut placeholders)? {
                return Ok(ToolAnswer::Skipped(sdk_note(&Note::new(
                    NoteKind::ForgeFailure,
                    why,
                ))));
            }
            if !r.neutralise.is_empty() {
                let mirror = copies.join(read_dir.unwrap_or_default());
                files = neutralised(&files, &run_dir, &mirror, &r.neutralise)?;
            }
            match &r.report {
                ReportFile::Output => {}
                ReportFile::Forge => {
                    placeholders.insert(
                        "report".to_owned(),
                        work.join("report").display().to_string(),
                    );
                }
                ReportFile::Named(n) => {
                    placeholders.insert("report".to_owned(), work.join(n).display().to_string());
                }
            }
        }
        let inputs = OpInputs {
            files: files.clone(),
            base: call.base.as_ref().map(|b| b.display().to_string()),
            reader: placeholders.clone(),
            stdin: call.stdin.clone(),
            cwd: Some(run_dir),
            timeout: None,
        };
        let out = match bound.run(&self.runner, &inputs) {
            OpOutcome::Ran(out) => out,
            OpOutcome::Usage(u) => return Ok(ToolAnswer::Skipped(sdk_note(&u.note()))),
            OpOutcome::Failed(f) => return Ok(ToolAnswer::Skipped(sdk_note(&f.note()))),
        };
        let Some(reader) = reader else {
            return Ok(ToolAnswer::Passed(Passed {
                exit: out.code(),
                stdout: out.stdout,
                stderr: out.stderr,
            }));
        };
        let report = match placeholders.get("report") {
            Some(p) if reader.report != ReportFile::Output => std::fs::read_to_string(p).ok(),
            _ => None,
        };
        let copy_dirs = [copies];
        let ctx = ReadContext {
            tool: &tool,
            root: &read_root,
            copies: &copy_dirs,
            scratch: Some(&req.tmp),
            dir: read_dir,
            file: None,
            report: report.as_deref(),
            diagnostics: Some(&bound.spec().diagnostics),
        };
        let hits = match reader.read(&out, &ctx) {
            ReadOutcome::Hits(h) => h,
            ReadOutcome::Skipped(n) => return Ok(ToolAnswer::Skipped(sdk_note(&n))),
        };
        let kept = kept_codes(req, &reader)?;
        let found = hits
            .into_iter()
            .filter(|h| {
                kept.as_ref()
                    .is_none_or(|k| h.code.as_ref().is_some_and(|c| k.contains(c)))
            })
            .filter(|h| bound.keeps(h.code.as_deref()))
            .map(|h| ToolFinding {
                file: h.path,
                line: h.line,
                column: h.column,
                code: h.code,
                message: h.message,
                severity: match h.severity {
                    Severity::Error => sdk::Severity::Error,
                    Severity::Advice => sdk::Severity::Advice,
                },
                fields: h.fields,
            })
            .collect();
        Ok(ToolAnswer::Read(found))
    }
}

/// The reader's `writes` (06 Formats, "Runs"), each under `work` and named by its placeholder; `Some(why)` for a
/// written file pack code cannot give (kept blocks of the project's files are the run's).
fn write_files(
    req: &ActionRequest,
    r: &ReaderSpec,
    call: &ToolCall,
    work: &Path,
    placeholders: &mut BTreeMap<String, String>,
) -> Result<Option<String>, SdkError> {
    for (name, w) in &r.writes {
        let text = match &w.from {
            WrittenFrom::Text(t) => per_code(t, &call.codes),
            WrittenFrom::Empty => String::new(),
            WrittenFrom::Data(entry) => match data_entry(req, entry)? {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            },
            WrittenFrom::Blocks { .. } => {
                return Ok(Some(format!(
                    "{}'s reader writes kept blocks of the project's files, which pack code cannot",
                    call.tool
                )));
            }
        };
        let path = work.join(&w.file);
        std::fs::write(&path, text).map_err(|source| SdkError::Io {
            path: path.clone(),
            source,
        })?;
        placeholders.insert(name.clone(), path.display().to_string());
    }
    Ok(None)
}

/// `text` with each line naming `{code}` written once per code.
fn per_code(text: &str, codes: &[String]) -> String {
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        if line.contains("{code}") {
            for c in codes {
                out.push_str(&line.replace("{code}", c));
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The data entry `<data>.<key>` of the request.
fn data_entry(req: &ActionRequest, entry: &str) -> Result<serde_json::Value, SdkError> {
    let (name, key) = entry.split_once('.').unwrap_or((entry, ""));
    let all: serde_json::Value = req.data.get(name)?;
    Ok(all.get(key).cloned().unwrap_or(serde_json::Value::Null))
}

/// The codes `keep` names, when the reader has one.
fn kept_codes(req: &ActionRequest, r: &ReaderSpec) -> Result<Option<Vec<String>>, SdkError> {
    let Some(entry) = &r.keep else {
        return Ok(None);
    };
    let v = data_entry(req, entry)?;
    Ok(Some(
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect(),
    ))
}

/// Copies of `files` with the reader's texts neutralised, laid out under `mirror` at their path (an absolute one by
/// its name); the copies' paths.
fn neutralised(
    files: &[String],
    run_dir: &Path,
    mirror: &Path,
    texts: &BTreeMap<String, String>,
) -> Result<Vec<String>, SdkError> {
    let mut out = Vec::new();
    for f in files {
        let p = Path::new(f);
        let (src, dst) = if p.is_absolute() {
            (
                p.to_path_buf(),
                mirror.join(p.file_name().unwrap_or_default()),
            )
        } else {
            (run_dir.join(p), mirror.join(p))
        };
        let mut text = std::fs::read_to_string(&src).map_err(|source| SdkError::Io {
            path: src.clone(),
            source,
        })?;
        for (from, to) in texts {
            text = text.replace(from, to);
        }
        if let Some(d) = dst.parent() {
            make_dir(d)?;
        }
        std::fs::write(&dst, text).map_err(|source| SdkError::Io {
            path: dst.clone(),
            source,
        })?;
        out.push(dst.display().to_string());
    }
    Ok(out)
}

fn make_dir(dir: &Path) -> Result<(), SdkError> {
    std::fs::create_dir_all(dir).map_err(|source| SdkError::Io {
        path: PathBuf::from(dir),
        source,
    })
}

/// A core note as the SDK's.
fn sdk_note(n: &Note) -> sdk::Note {
    let kind = match n.kind {
        NoteKind::MissingTool => sdk::NoteKind::MissingTool,
        NoteKind::NotEnforced => sdk::NoteKind::NotEnforced,
        NoteKind::NotApplicable => sdk::NoteKind::NotApplicable,
        NoteKind::Machine => sdk::NoteKind::Machine,
        NoteKind::Config => sdk::NoteKind::Config,
        NoteKind::ForgeFailure => sdk::NoteKind::ForgeFailure,
    };
    sdk::Note {
        kind,
        text: n.text.clone(),
    }
}

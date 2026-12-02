//! A project's own whole-project tool an extension runs (import-linter; knip,
//! dependency-cruiser and jscpd are their adapters' readers, §16.5): Forge brings none and writes
//! no config of theirs. It reports on the whole project, so the extension keeps what the change
//! touched or caused ([`forge_check::builtins::whole`]).
//!
//! A tool the project does not have, a release its adapter does not cover, or a run that fails
//! is a note for the person; the check then passes.

use std::path::{Path, PathBuf};

use forge_check::base_tree::BaseTree;
use forge_check::builtins::whole::{Located, attributed_report, touches};
use forge_check::builtins::{RunMode, ToolOutput, ToolRun, skipped};
use forge_core::builtin::{BuiltinCtx, Scope};
use forge_core::{Finding, Note, NoteKind, Report};

use crate::Options;
use crate::support::extra::Extra;
use crate::support::git::note;

/// One run of a builtin of this module.
pub struct Run<'a> {
    pub ctx: &'a BuiltinCtx,
    pub x: &'a Extra,
    pub opts: &'a Options,
}

impl Run<'_> {
    pub fn root(&self) -> &Path {
        &self.ctx.root
    }

    /// `--all` (CI's full run): every finding counts.
    pub fn all(&self) -> bool {
        self.x.mode == RunMode::All || self.ctx.scope == Scope::All
    }

    pub fn changed(&self, path: &str) -> bool {
        self.ctx.changed.iter().any(|c| c == path)
    }

    pub fn note(&self, kind: NoteKind, text: impl Into<String>) -> Note {
        note(self.ctx, kind, text)
    }

    /// The base copy of a changed file.
    pub fn base_text(&self, path: &str) -> Option<String> {
        let p = self.ctx.base.as_ref()?.join(path);
        std::fs::read_to_string(p).ok()
    }

    /// `op` of the project's `tool` in `dir`, as its adapter says; a note when it cannot run.
    pub fn tool(
        &self,
        dir: &Path,
        tool: &str,
        op: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<ToolOutput, Note> {
        match self.opts.tools.run_env(dir, dir, tool, op, args, env) {
            ToolRun::Ran(o) => Ok(o),
            ToolRun::Missing(why) => Err(self.note(NoteKind::MissingTool, skipped(&why))),
            ToolRun::Unsupported(why) => Err(self.note(NoteKind::NotEnforced, why)),
        }
    }

    /// The note of a run that failed.
    pub fn failed(&self, tool: &str, out: &ToolOutput) -> Note {
        self.note(
            NoteKind::ForgeFailure,
            format!(
                "not checked: {tool} could not run (exit {}: {})",
                out.status,
                last_line(&out.text())
            ),
        )
    }

    /// The tree as it was at the base, with the project's installed dependencies.
    pub(crate) fn base_tree(&self) -> Result<BaseTree, String> {
        let inbase: Vec<String> = self
            .ctx
            .changed
            .iter()
            .filter(|p| self.ctx.base.as_ref().is_some_and(|b| b.join(p).is_file()))
            .cloned()
            .collect();
        let base = self.ctx.base.clone();
        forge_check::base_tree::build_at(
            self.root(),
            &|f| self.changed(f),
            &inbase,
            &|f| {
                let p: PathBuf = base.as_ref()?.join(f);
                p.is_file().then_some(p)
            },
            self.x.roles.patterns(forge_check::base_tree::TOOL_CACHES),
        )
    }

    /// The findings that count of a tool whose findings always name what the change touched
    /// (an import chain holds the import the change added; a duplicate, the copy it made).
    pub fn touched<T: Located + Clone>(&self, now: Vec<T>) -> Vec<T> {
        if self.all() {
            return now;
        }
        let changed = |p: &str| self.changed(p);
        now.into_iter().filter(|f| touches(f, &changed)).collect()
    }

    /// The report: `errors` fail the check, `advice` is given at Stop once per turn.
    pub fn report(&self, errors: Vec<Finding>, advice: Vec<Finding>, notes: Vec<Note>) -> Report {
        let mut r = attributed_report(self.ctx, self.x, errors, advice);
        r.notes.extend(notes);
        r
    }

    pub fn only_note(&self, n: Note) -> Report {
        Report {
            findings: Vec::new(),
            notes: vec![n],
        }
    }
}

/// The last non-blank line of a tool's output, without colours.
pub fn last_line(text: &str) -> String {
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("regex");
    ansi.replace_all(text, "")
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or("no output")
        .trim()
        .to_owned()
}

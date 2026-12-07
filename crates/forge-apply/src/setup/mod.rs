//! Setups (spec 05.66–05.93): what Forge proposes to change in the project's own files. A proposal is made from
//! the repository as it is ([`propose`]); once accepted ([`accept`]) its edits are written by the one writer as
//! [`Ownership::SetupWritten`] changes, its commands run through the caller's [`SetupRunner`], and everything it
//! changed is put back when an action fails (05.75). Nothing records an accepted setup's changes (05.78); the
//! include line, Forge's only setup-made artifact, is the change set's ([`crate::diff`]), not this module's.

mod edit;
mod propose;

use std::collections::BTreeSet;

use forge_core::ids::{SetupId, ToolId};
use forge_packs::CodeRef;
use forge_packs::ids::{ActionId, OpName};
use forge_packs::model::code::kind;
use forge_packs::model::items::Setup;
use forge_sdk::setup::{DevPackage, SetupResponse};
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Ownership};
use crate::change::{After, Change, Edit};
use crate::place::{ArtifactPath, Bases};
use crate::write::perform_all;
use edit::{file_edit, lacking};
pub use propose::propose;

/// What the caller runs for setups: package managers, tool operations and pack extensions, through forge-tools and
/// forge-sdk with the World.
pub trait SetupRunner {
    /// The packages of `packages` the unit does not declare yet (05.82); empty when its package manager is unknown
    /// or has no `add-dev` operation (05.84).
    fn missing_packages(&self, unit: &str, packages: &[DevPackage]) -> Vec<DevPackage>;
    /// The package `add: {tool}` adds: the tool's package at the oldest release its tool file drives (05.83).
    fn tool_package(&self, unit: &str, tool: &ToolId) -> Option<DevPackage>;
    /// Adds development packages with the unit's package manager.
    fn add_packages(&self, unit: &str, packages: &[DevPackage]) -> Result<(), String>;
    /// Runs a tool operation in the unit.
    fn operation(&self, unit: &str, tool: &ToolId, op: &OpName) -> Result<(), String>;
    /// The files a command in the unit may change (manifests, locks), repository-relative: put back on failure.
    fn touches(&self, unit: &str) -> Vec<String>;
    /// Calls a `setup-action` extension (forge-sdk) with its value in the unit.
    fn extension(&self, code: &CodeRef<kind::SetupAction>, unit: &str, value: &Value) -> SetupResponse;
}

/// A command an accepted setup runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Development packages, with the unit's package manager.
    AddPackages {
        /// The unit's directory.
        unit: String,
        /// The packages.
        packages: Vec<DevPackage>,
    },
    /// A tool operation.
    Operation {
        /// The unit's directory.
        unit: String,
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
    },
}

impl Command {
    /// The directory of the unit it runs in.
    pub fn unit(&self) -> &str {
        match self {
            Command::AddPackages { unit, .. } | Command::Operation { unit, .. } => unit,
        }
    }
}

/// One open setup, as it would change the repository now.
#[derive(Debug, Clone)]
pub struct SetupProposal {
    /// The setup.
    pub setup: SetupId,
    /// Its title.
    pub title: String,
    /// Each action with something to do: what it does.
    pub what: Vec<String>,
    /// Why, for the question.
    pub why: Option<String>,
    /// What to say when an action fails.
    pub failed: Option<String>,
    /// Its file edits, as changes owned by the project once written.
    pub changes: Vec<Change>,
    /// Its commands, in order, after the edits.
    pub commands: Vec<Command>,
}

impl SetupProposal {
    /// The question's text (05.70): `<what>, <what>… (<why>)`.
    pub fn question(&self) -> String {
        match &self.why {
            Some(why) => format!("{} ({why})", self.what.join(", ")),
            None => self.what.join(", "),
        }
    }

    /// The files it changes, for apply's `to commit` line (05.76).
    pub fn files(&self) -> Vec<&ArtifactPath> {
        self.changes.iter().map(|c| &c.path).collect()
    }
}

/// An accepted setup that failed: everything it changed is back as it was (05.75).
#[derive(Debug, thiserror::Error)]
#[error("{title}: {failed} ({error})")]
pub struct SetupFailure {
    /// The setup's title.
    pub title: String,
    /// The failing action's `failed` text, or what it did.
    pub failed: String,
    /// The error.
    pub error: String,
}

fn join(dir: &str, rel: &str) -> String {
    if dir.is_empty() { rel.to_owned() } else { format!("{dir}/{rel}") }
}

/// A setup's write of `path`, never recorded (05.78): `after` is its text, `None` deletes it.
fn setup_written(path: ArtifactPath, before: Option<String>, after: Option<String>) -> Change {
    Change {
        path,
        ownership: Ownership::SetupWritten,
        audience: Audience::Shared,
        consent: Consent::None,
        edits: vec![if after.is_some() { Edit::WriteFile } else { Edit::DeleteFile }],
        after: after.map_or(After::Deleted, |text| After::Text { text, mode: FileMode::Plain }),
        before,
        stuck: false,
        record: Vec::new(),
    }
}

/// Accepts a proposal: writes its edits through the one writer, then runs its commands; on any failure puts back
/// every file it changed (its edits and the files its commands may change) and says so (05.74, 05.75). Returns the
/// files it changed.
pub fn accept(p: &SetupProposal, bases: &Bases, runner: &dyn SetupRunner) -> Result<Vec<ArtifactPath>, SetupFailure> {
    let fail = |error: String| SetupFailure {
        title: p.title.clone(),
        failed: p.failed.clone().unwrap_or_else(|| p.what.join(", ")),
        error,
    };
    let mut watched: BTreeSet<ArtifactPath> = p.changes.iter().map(|c| c.path.clone()).collect();
    for c in &p.commands {
        watched.extend(runner.touches(c.unit()).iter().filter_map(|f| ArtifactPath::base(f).ok()));
    }
    let snapshot: Vec<(ArtifactPath, Option<String>)> = watched
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(bases.abs(&path)).ok();
            (path, text)
        })
        .collect();
    let put_back = || {
        let now = |path: &ArtifactPath| std::fs::read_to_string(bases.abs(path)).ok();
        let undo: Vec<Change> = snapshot
            .iter()
            .filter(|(path, was)| now(path) != *was)
            .map(|(path, was)| setup_written(path.clone(), now(path), was.clone()))
            .collect();
        let _ = perform_all(undo.iter(), bases);
    };
    let (_, failure) = perform_all(p.changes.iter(), bases);
    if let Some(e) = failure {
        put_back();
        return Err(fail(e.to_string()));
    }
    for c in &p.commands {
        let res = match c {
            Command::AddPackages { unit, packages } => runner.add_packages(unit, packages),
            Command::Operation { unit, tool, op } => runner.operation(unit, tool, op),
        };
        if let Err(e) = res {
            put_back();
            return Err(fail(e));
        }
    }
    Ok(snapshot
        .into_iter()
        .filter(|(path, was)| std::fs::read_to_string(bases.abs(path)).ok() != *was)
        .map(|(path, _)| path)
        .collect())
}

/// The file a setup action's edit writes in a unit (`toml`, `json`, `yaml` and `ini` actions), repository-relative;
/// `None` for an action that edits no single file, or an unknown action.
pub fn action_file(setup: &Setup, action: &ActionId, unit: &str) -> Option<String> {
    let step = &setup.actions.iter().find(|a| a.id.as_ref() == Some(action))?.step;
    step.file().map(|f| join(unit, f))
}

/// One setup action's edit, written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionWritten {
    /// The file it changed, repository-relative.
    pub file: String,
    /// Each key it added with the action's value, in the action's order (04.54): a `toml` or `ini` key as `keys`
    /// names it, a `json` pointer without its leading `/` and with `/` read as `.`, a `yaml` key; a string value as
    /// it is, any other as JSON.
    pub added: Vec<(String, String)>,
}

impl ActionWritten {
    /// The advice the agent reads (04.54): `<file>: added <key> = <value>, ….`
    pub fn advice(&self) -> String {
        let keys: Vec<String> = self.added.iter().map(|(k, v)| format!("{k} = {v}")).collect();
        format!("{}: added {}.", self.file, keys.join(", "))
    }
}

/// Performs one setup action's file edit now (04.54: a file the change created gets the edit of the action a
/// `keys` enforcement names before it is asserted): one [`Ownership::SetupWritten`] change written by the one
/// writer and, like an accepted setup's, never recorded (05.78). `Ok(None)`: the file already has what the action
/// adds, or the action edits no single file. `unit` is the unit's directory.
pub fn write_action(
    setup: &Setup,
    action: &ActionId,
    unit: &str,
    bases: &Bases,
) -> Result<Option<ActionWritten>, String> {
    let Some(found) = setup.actions.iter().find(|a| a.id.as_ref() == Some(action)) else {
        return Err(format!("{}: no action {action}", setup.id));
    };
    let Some(file) = action_file(setup, action, unit) else {
        return Ok(None);
    };
    let path = ArtifactPath::base(&file).map_err(|e| e.to_string())?;
    let actual = Actual::new(bases.clone());
    let before = actual.text(&path).map_err(|e| e.to_string())?;
    let added = lacking(&found.step, before.as_deref());
    if added.is_empty() {
        return Ok(None);
    }
    let Some(after) = file_edit(&found.step, before.as_deref()).transpose()? else {
        return Ok(None);
    };
    let change = setup_written(path, before, Some(after));
    if let (_, Some(e)) = perform_all(std::iter::once(&change), bases) {
        return Err(e.to_string());
    }
    Ok(Some(ActionWritten { file, added }))
}

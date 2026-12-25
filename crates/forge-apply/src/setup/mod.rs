//! Setups (spec 05.66–05.93): what Forge proposes to change in the project's own files. A proposal is made from
//! the repository as it is ([`propose`]); once accepted ([`accept`]) its edits are written by the one writer as
//! [`Ownership::SetupWritten`] changes, its commands run through the caller's [`SetupRunner`], and everything it
//! changed is put back when an action fails (05.75). A setup whose packages the project does not declare waits for
//! them (05.82): Forge never installs a package. Nothing records an accepted setup's changes (05.78); the
//! include line, Forge's only setup-made artifact, is the change set's ([`crate::diff`]), not this module's.

mod edit;
mod propose;

use std::collections::BTreeMap;

use forge_core::fs::read_optional;
use forge_core::hash::Sha256Hex;
use forge_core::ids::{SetupId, ToolId};
use forge_core::world::World;
use forge_core::world::interrupt::requested;
use forge_packs::CodeRef;
use forge_packs::ids::EcosystemId;
use forge_packs::ids::{ActionId, OpName};
use forge_packs::model::code::kind;
use forge_packs::model::items::Setup;
use forge_sdk::setup::{DevPackage, SetupResponse};
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Ownership};
use crate::change::{After, Change, Edit};
use crate::journal::{Journal, JournalError, Turn, written_hash};
use crate::place::{ArtifactPath, Bases};
use crate::write::{Snapshot, Stale, delete, holds, perform_all};
use edit::{Edited, with_values};
pub use propose::{Proposer, propose, propose_again};

/// What the caller runs for setups: tool operations and pack extensions, through forge-tools and forge-sdk with the
/// World.
pub trait SetupRunner {
    /// The packages of `packages` the unit does not declare yet (05.82).
    fn missing_packages(&self, unit: &str, packages: &[DevPackage]) -> Vec<DevPackage>;
    /// The package `add: <tool>` needs: the tool's package of `ecosystem` at the oldest release its tool file drives
    /// (05.83).
    fn tool_package(&self, ecosystem: &EcosystemId, tool: &ToolId) -> Option<DevPackage>;
    /// Runs a setup's tool operation in its unit.
    fn operation(&self, command: &Command) -> Result<(), String>;
    /// The files a command in the unit may change (manifests, locks), repository-relative: put back on failure.
    fn touches(&self, unit: &str) -> Vec<String>;
    /// Calls a `setup-action` extension (forge-sdk) of `setup` with its value in the unit.
    fn extension(&self, setup: &Setup, code: &CodeRef<kind::SetupAction>, unit: &str, value: &Value) -> SetupResponse;
}

/// A command an accepted setup runs: a tool operation in a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The unit's directory.
    pub unit: String,
    /// The tool.
    pub tool: ToolId,
    /// The operation.
    pub op: OpName,
    /// The file it creates, repository-relative: with it there, there is nothing to run (05.86).
    pub creates: Option<String>,
    /// What to say when it fails: its action's `failed` text, or what the action does.
    pub failed: String,
}

/// What an accepted setup does once its edits are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    /// Runs a tool operation.
    Command(Command),
    /// Deletes a file.
    Delete(Deletion),
}

/// A file an accepted setup deletes, a binary one too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deletion {
    /// The file.
    pub path: ArtifactPath,
    /// The hash of what it held when the setup was proposed.
    was: Sha256Hex,
    /// What to say when it fails, as a [`Command`]'s.
    failed: String,
}

/// A file edit of a setup.
#[derive(Debug, Clone)]
pub struct FileChange {
    /// The change, owned by the project once written.
    pub change: Change,
    /// What to say when it fails, as a [`Command`]'s: the last action's that edits the file.
    pub failed: String,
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
    /// Its file edits.
    pub files: Vec<FileChange>,
    /// Its commands and deletions, in order, after the edits.
    pub runs: Vec<Run>,
}

impl SetupProposal {
    /// The question's text (05.70): `<what>, <what>… (<why>)`.
    pub fn question(&self) -> String {
        match &self.why {
            Some(why) => format!("{} ({why})", self.what.join(", ")),
            None => self.what.join(", "),
        }
    }

    /// The file that is no longer as the proposal read it: one it edits, or one a command of its creates.
    pub fn stale(&self, bases: &Bases) -> Option<String> {
        let as_read = |c: &Change| holds(&bases.abs(&c.path), c.before.as_deref()).unwrap_or(false);
        let edited = self.files.iter().map(|f| &f.change).find(|c| !as_read(c)).map(|c| c.path.to_string());
        let moved = |run: &Run| match run {
            Run::Command(c) => c.creates.clone().filter(|f| bases.base().join(f).exists()),
            Run::Delete(d) => {
                let now = read_optional(&bases.abs(&d.path)).ok().flatten();
                (now.map(|bytes| Sha256Hex::of_bytes(&bytes)).as_ref() != Some(&d.was)).then(|| d.path.to_string())
            }
        };
        edited.or_else(|| self.runs.iter().find_map(moved))
    }
}

/// How an accepted setup ended.
#[derive(Debug)]
pub enum Accepted {
    /// Done: the files it changed.
    Changed(Vec<ArtifactPath>),
    /// A file it was proposed on changed before this command could write: nothing was done, it is to be proposed again
    /// (10.95).
    Stale(Stale),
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

/// A setup's write of the text `after` at `path`, never recorded (05.78).
fn setup_written(path: ArtifactPath, before: Option<String>, after: String) -> Change {
    Change {
        path,
        ownership: Ownership::SetupWritten,
        audience: Audience::Shared,
        consent: Consent::None,
        edits: vec![Edit::WriteFile],
        after: After::Text { text: after, mode: FileMode::Plain },
        before,
        stuck: false,
        record: Vec::new(),
    }
}

/// Accepts a proposal: writes its edits through the one writer, then its commands and deletions; on any failure, and when a
/// signal comes meanwhile, puts back every file it changed (its edits and the files its commands may change) and says
/// so (05.74, 05.75, 10.91).
pub fn accept(
    world: &World,
    p: &SetupProposal,
    bases: &Bases,
    runner: &dyn SetupRunner,
) -> Result<Accepted, SetupFailure> {
    let failure = |failed: String, error: String| SetupFailure { title: p.title.clone(), failed, error };
    let mut watched: BTreeMap<ArtifactPath, Option<Sha256Hex>> = BTreeMap::new();
    for run in &p.runs {
        match run {
            Run::Command(c) => {
                let touched = runner.touches(&c.unit);
                watched.extend(touched.iter().filter_map(|f| Some((ArtifactPath::base(f).ok()?, None))));
            }
            Run::Delete(d) => {
                watched.insert(d.path.clone(), None);
            }
        }
    }
    watched.extend(p.files.iter().map(|f| (f.change.path.clone(), written_hash(&f.change))));
    // a file that cannot be read could not be put back: nothing is changed
    let refused = |e: &dyn std::fmt::Display| failure(p.what.join(", "), e.to_string());
    let turn = match Turn::take(bases) {
        Err(JournalError::Left(path)) => return Ok(Accepted::Stale(Stale(path.display().to_string()))),
        turn => turn.map_err(|e| refused(&e))?,
    };
    if let Some(file) = p.stale(bases) {
        return Ok(Accepted::Stale(Stale(file)));
    }
    let before = Snapshot::of(watched, bases).map_err(|e| refused(&e))?;
    let journal = Journal::Setup { title: p.title.clone(), files: before.clone() };
    let writing = turn.start(world, &journal).map_err(|e| refused(&e))?;
    let write = || match perform_all(p.files.iter().map(|f| &f.change), bases) {
        (done, Some(e)) => Err((&p.files[done.len()].failed, e.to_string())),
        (_, None) => Ok(()),
    };
    let run = || {
        p.runs.iter().try_for_each(|run| {
            let (ran, failed) = match run {
                Run::Command(c) => (runner.operation(c), &c.failed),
                Run::Delete(d) => (delete(&d.path, bases).map_err(|e| format!("{}: {e}", d.path)), &d.failed),
            };
            if requested() { Err((failed, "stopped".to_owned())) } else { ran.map_err(|e| (failed, e)) }
        })
    };
    if let Err((failed, mut error)) = write().and_then(|()| run()) {
        let left = before.put_back(bases);
        if !left.is_empty() {
            error.push_str(&format!("; not put back: {}", left.join(", ")));
        }
        writing.done().map_err(|e| failure(failed.clone(), format!("{error}; {e}")))?;
        return Err(failure(failed.clone(), error));
    }
    let changed = before.changed(bases);
    writing.done().map_err(|e| refused(&e))?;
    Ok(Accepted::Changed(changed))
}

/// The file a setup action sets values in (`set`) in a unit, repository-relative; `None` for an action that does
/// something else, an unknown action, or a file its unit's path would put above the repository's root.
pub fn action_file(setup: &Setup, action: &ActionId, unit: &str) -> Option<String> {
    setup.action(action)?.step.set().and_then(|set| forge_core::relpath::join(unit, &set.file))
}

/// One setup action's edit, written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionWritten {
    /// The file it changed, repository-relative.
    pub file: String,
    /// Each path it set and its value, in the action's order (04.54): the path as the setup writes it; a string value
    /// as it is, any other as JSON.
    pub added: Vec<(String, String)>,
}

impl ActionWritten {
    /// The advice the agent reads (04.54): `<file>: added <key> = <value>, ….`
    pub fn advice(&self) -> String {
        let keys: Vec<String> = self.added.iter().map(|(k, v)| format!("{k} = {v}")).collect();
        format!("{}: added {}.", self.file, keys.join(", "))
    }
}

/// Sets one setup action's values now (04.54: a file the change created gets the edit of the action a
/// `settings` enforcement names before it is checked): one [`Ownership::SetupWritten`] change written by the one
/// writer and, like an accepted setup's, never recorded (05.78). `Ok(None)`: the file already has what the action
/// adds, or the action sets no values. `unit` is the unit's directory.
pub fn write_action(
    setup: &Setup,
    action: &ActionId,
    unit: &str,
    bases: &Bases,
) -> Result<Option<ActionWritten>, String> {
    let Some(found) = setup.action(action) else {
        return Err(format!("{}: no action {action}", setup.id));
    };
    let (Some(set), Some(file)) = (found.step.set(), action_file(setup, action, unit)) else {
        return Ok(None);
    };
    let path = ArtifactPath::base(&file).map_err(|e| e.to_string())?;
    let actual = Actual::new(bases.clone());
    let before = actual.text(&path).map_err(|e| e.to_string())?;
    let Some(Edited { text, added }) = with_values(set, before.as_deref())? else { return Ok(None) };
    let change = setup_written(path, before, text);
    if let (_, Some(e)) = perform_all(std::iter::once(&change), bases) {
        return Err(e.to_string());
    }
    Ok(Some(ActionWritten { file, added }))
}

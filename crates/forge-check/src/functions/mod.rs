//! The engine functions (04.72): `lock-sync`, `lock-updated`, `test-edits`, under the one contract of engine
//! functions and pack extensions (08.56). Each reads only its action request and the ports; what differs between
//! runs comes from the request's trigger through the run policy (08.6), never from a branch on the kind of run.

mod locks;
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_core::ids::RuleId;
use forge_model::EcosystemCode;
use forge_packs::Catalog;
use forge_packs::model::code::Builtin;
use forge_sdk::Registry;
use forge_sdk::action::{
    ActionRequest, ActionResponse, Candidate, Coverage, Location, Note, NoteKind, Nowhere, Severity,
};

pub use tests::{ApprovedTests, TestBlocks, TestEdit, TestEditKind};

use crate::exec::EngineFunctions;
use crate::manifest::Manifests;

/// This Forge's engine functions, given what they read beyond the request: the catalog (languages, role markers),
/// the ecosystems' code (manifests read at two moments), the rules active here (a lock's `kept_by`) and the test
/// edits the session approved this turn (09.51).
#[derive(Clone, Copy)]
pub struct Engine<'a> {
    catalog: &'a Catalog,
    code: &'a (dyn EcosystemCode + Sync),
    active: &'a BTreeSet<RuleId>,
    approved: &'a ApprovedTests,
}

impl std::fmt::Debug for Engine<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").field("active", &self.active.len()).finish_non_exhaustive()
    }
}

impl<'a> Engine<'a> {
    /// The engine functions over `catalog` and `code`, with the rules `active` in the plan and the test edits
    /// `approved` this turn.
    pub fn new(
        catalog: &'a Catalog,
        code: &'a (dyn EcosystemCode + Sync),
        active: &'a BTreeSet<RuleId>,
        approved: &'a ApprovedTests,
    ) -> Engine<'a> {
        Engine { catalog, code, active, approved }
    }

    fn manifests(&self) -> Manifests<'a> {
        Manifests { catalog: self.catalog, code: self.code }
    }
}

/// An engine function: its answer to a request, given the ports and what it reads beyond them.
type Function = fn(&Engine<'_>, &ActionRequest, &forge_sdk::Ports<'_>) -> ActionResponse;

/// The engine functions, each with its declaration (04.72): the one list the registry and the calls read.
const FUNCTIONS: [(&str, Builtin, Function); 3] = [
    ("lock-sync", Builtin::Function { review: false }, locks::lock_sync),
    ("lock-updated", Builtin::Function { review: false }, locks::lock_updated),
    ("test-edits", Builtin::Function { review: true }, tests::test_edits),
];

/// Registers the engine functions' declarations with the pack code, for the loader (04.72).
pub fn register(registry: &mut Registry) {
    registry.builtins(FUNCTIONS.iter().map(|(name, builtin, _)| (*name, *builtin)));
}

impl EngineFunctions for Engine<'_> {
    fn call(&self, function: &str, request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse {
        match FUNCTIONS.iter().find(|(name, _, _)| *name == function) {
            Some((_, _, f)) => f(self, request, ports),
            None => ActionResponse::skipped(format!("this Forge has no engine function {function}")),
        }
    }
}

/// What a function reads of the change: each path unit-relative, its base copy, whether it is still there.
pub(crate) struct Moments<'r> {
    request: &'r ActionRequest,
}

impl<'r> Moments<'r> {
    fn of(request: &'r ActionRequest) -> Moments<'r> {
        Moments { request }
    }

    fn change(&self) -> Option<&'r forge_sdk::action::Change> {
        match &self.request.change {
            Coverage::Whole => None,
            Coverage::Change(c) => Some(c),
        }
    }

    /// A unit-relative path in the tree now.
    fn now_path(&self, path: &str) -> PathBuf {
        self.request.unit_dir().join(path)
    }

    /// Its text now.
    fn now(&self, path: &str) -> Option<String> {
        read(&self.now_path(path))
    }

    /// Whether it exists now.
    fn exists(&self, path: &str) -> bool {
        self.now_path(path).is_file()
    }

    /// Its text at the base, when the base had it; `None` in the full report.
    fn base(&self, path: &str) -> Option<String> {
        let c = self.change()?;
        c.in_base.iter().any(|p| p == path).then(|| read(&c.base_copies.join(path))).flatten()
    }

    /// Whether the base had it: a changed path the base had, or an unchanged path that exists.
    fn existed(&self, path: &str) -> bool {
        match self.change() {
            None => self.exists(path),
            Some(c) if c.changed.iter().any(|p| p == path) => c.in_base.iter().any(|p| p == path),
            Some(_) => self.exists(path),
        }
    }

    /// Whether the change changed it.
    fn changed(&self, path: &str) -> bool {
        self.change().is_some_and(|c| c.changed.iter().any(|p| p == path))
    }
}

fn read(path: &std::path::Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// A candidate about `file` (unit-relative) as a whole.
fn at_file(file: &str, message: String, severity: Severity) -> Candidate {
    Candidate { location: Location::File { file: file.to_owned() }, message, code: None, severity }
}

/// A candidate about no file.
fn nowhere(message: String, severity: Severity) -> Candidate {
    Candidate { location: Location::Nowhere(Nowhere::Nowhere), message, code: None, severity }
}

/// A `forge-failure` answer (08.60).
fn failed(text: String) -> ActionResponse {
    ActionResponse::ran(Vec::new(), forge_sdk::action::Attribution::SelfAttributed)
        .with_note(Note { kind: NoteKind::ForgeFailure, text })
}

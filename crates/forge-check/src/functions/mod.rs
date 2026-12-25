//! The engine functions (04.72): `lock-sync`, `lock-updated`, `test-edits`, under the one contract of engine
//! functions and pack extensions (08.56). Each reads only its action request and the ports; what differs between
//! runs comes from the request's trigger through the run policy (08.6), never from a branch on the kind of run.

mod locks;
mod tests;

use forge_model::{EcosystemCode, ProjectFacts};
use forge_packs::Catalog;
use forge_packs::model::code::{Builtin, Reads};
use forge_sdk::Registry;
use forge_sdk::action::{ActionRequest, ActionResponse, Candidate, Change, Coverage, Location, Nowhere, Severity};
use forge_sdk::files::FileView;

pub use tests::{ApprovedTests, TestBlocks, TestEdit, TestEditKind};

use crate::manifest::Manifests;

/// The engine functions, with what they read beyond their request: the catalog (languages), the ecosystems'
/// code (manifests read at two moments), the project's facts (its units, its locks, where a path belongs) and the test
/// edits the session approved this turn (09.51).
#[derive(Clone, Copy)]
pub(crate) struct Engine<'a> {
    pub(crate) catalog: &'a Catalog,
    pub(crate) code: &'a dyn EcosystemCode,
    pub(crate) facts: &'a ProjectFacts<'a>,
    pub(crate) approved: &'a ApprovedTests,
}

impl<'a> Engine<'a> {
    /// The manifests' declared dependencies, read from texts (04.72).
    pub(crate) fn manifests(&self) -> Manifests<'a> {
        Manifests { catalog: self.catalog, code: self.code }
    }

    /// Calls the function `name` (04.72).
    pub(crate) fn call(&self, name: &str, request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse {
        match FUNCTIONS.iter().find(|(f, _, _)| *f == name) {
            Some((_, _, Function::Tree(f))) => f(self, request, ports),
            Some((_, _, Function::Change(f))) => match &request.change {
                Coverage::Change(change) => f(self, request, change),
                Coverage::Whole => ActionResponse::without_change(),
            },
            None => ActionResponse::failure(&format!("this Forge has no function {name}")),
        }
    }
}

/// An engine function: its answer to a request, given what it reads beyond it. Its type says what it judges, as a
/// check's does ([`forge_sdk::action::CheckFn`]).
#[derive(Clone, Copy)]
enum Function {
    /// Reads the tree the run reads, with the ports.
    Tree(fn(&Engine<'_>, &ActionRequest, &forge_sdk::Ports<'_>) -> ActionResponse),
    /// Reads what the change does (08.28).
    Change(fn(&Engine<'_>, &ActionRequest, &Change) -> ActionResponse),
}

/// Whether a rule's `review` rests on a function (04.20).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Review {
    No,
    Yes,
}

/// The engine functions (04.72): the one list the registry and the calls read.
const FUNCTIONS: [(&str, Review, Function); 3] = [
    (locks::LOCK_SYNC, Review::No, Function::Tree(locks::lock_sync)),
    ("lock-updated", Review::No, Function::Change(locks::lock_updated)),
    ("test-edits", Review::Yes, Function::Change(tests::test_edits)),
];

/// Registers the engine functions' declarations with the pack code, for the loader (04.72).
pub fn register(registry: &mut Registry) {
    registry.builtins(FUNCTIONS.iter().map(|(name, review, function)| {
        let reads = match function {
            Function::Tree(_) => Reads::Tree,
            Function::Change(_) => Reads::Change,
        };
        (*name, Builtin::Function { reads, review: *review == Review::Yes })
    }));
}

/// What a function reads of the change: each path unit-relative, its base copy, whether it is still there.
pub(crate) struct Moments<'r> {
    request: &'r ActionRequest,
}

impl<'r> Moments<'r> {
    fn of(request: &'r ActionRequest) -> Moments<'r> {
        Moments { request }
    }

    fn change(&self) -> Option<&'r Change> {
        match &self.request.change {
            Coverage::Whole => None,
            Coverage::Change(c) => Some(c),
        }
    }

    /// The unit's files now.
    fn tree(&self) -> FileView {
        FileView::new(self.request.unit_dir())
    }

    /// Its text now.
    fn now(&self, path: &str) -> Option<String> {
        match self.change() {
            Some(c) => c.text_now(&self.request.unit_dir(), path),
            None => forge_core::fs::read_lossy(&self.tree().path(path).ok()?),
        }
    }

    /// Whether it exists now.
    fn exists(&self, path: &str) -> bool {
        self.tree().is_file(path)
    }

    /// Its text at the base, when the base had it; `None` in the full report.
    fn base(&self, path: &str) -> Option<String> {
        self.change()?.text_at_base(&self.request.unit_dir(), path)
    }

    /// Whether the base had it: a changed path the base had, or an unchanged path that exists.
    fn existed(&self, path: &str) -> bool {
        self.change().map_or_else(|| self.exists(path), |c| c.existed(&self.request.unit_dir(), path))
    }

    /// Whether the change changed it.
    fn changed(&self, path: &str) -> bool {
        self.change().is_some_and(|c| c.is_changed(path))
    }
}

/// A candidate about `file` (unit-relative) as a whole.
fn at_file(file: &str, message: String, severity: Severity) -> Candidate {
    Candidate {
        location: Location::File { file: file.to_owned() },
        message,
        code: None,
        severity,
        unread: false,
        same: None,
    }
}

/// A candidate about no file.
fn nowhere(message: String, severity: Severity) -> Candidate {
    Candidate {
        location: Location::Nowhere(Nowhere::Nowhere),
        message,
        code: None,
        severity,
        unread: false,
        same: None,
    }
}

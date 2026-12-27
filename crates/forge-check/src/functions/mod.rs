//! The engine functions (04.72): `lock-sync`, `lock-updated`, `test-edits`, under the one contract of engine
//! functions and pack extensions (08.56). Each reads only its action request and the ports; what differs between
//! runs comes from the request's trigger through the run policy (08.6), never from a branch on the kind of run.

mod locks;
mod tests;

use forge_model::{EcosystemCode, ProjectFacts};
use forge_packs::Catalog;
use forge_packs::model::code::{Builtin, Reads};
use forge_sdk::Registry;
use forge_sdk::action::{ActionRequest, ActionResponse, Candidate, Change, Coverage, Location, Severity};

pub use tests::{ApprovedTests, TestBlocks, TestEdit, TestEditKind};

use crate::exec::astgrep;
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

/// Registers with the pack code, for the loader, the engine functions' declarations (04.72) and how an ast-grep rule is
/// checked (04.22).
pub fn register(registry: &mut Registry) {
    registry.builtins(FUNCTIONS.iter().map(|(name, review, function)| {
        let reads = match function {
            Function::Tree(_) => Reads::Tree,
            Function::Change(_) => Reads::Change,
        };
        (*name, Builtin::Function { reads, review: *review == Review::Yes })
    }));
    registry.ast_grep(astgrep::grammars(), astgrep::check);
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
    Candidate { location: Location::Nowhere, message, code: None, severity, unread: false, same: None }
}

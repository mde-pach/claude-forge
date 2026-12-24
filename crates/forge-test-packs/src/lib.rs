//! A test's pack files loaded beside the bundled packs, with the code the binary is built with, in the test's own
//! process: the one loader of the in-memory tests in `crates/*/tests` (ADR 0007). It is not part of `forge-tests`,
//! whose behaviour tests import no `forge_*` crate.

use forge_check::AstGrammars;
use forge_packs::{BundledChecks, Catalog, FileTree, Inputs, Issues};
use forge_sdk::{Built, Registry};
use forge_tests::{LoadIssues, Pack, Value, json};

/// The registry as the binary composes it.
#[path = "../../forge-cli/src/code.rs"]
mod code;

/// Every piece of pack code this Forge is built with, and the engine's built-ins.
pub fn registry() -> Registry {
    code::registry()
}

/// The `.forge/` of a repository, with the words of the harness's `Project` for packs and load issues.
#[derive(Debug)]
pub struct Load(tempfile::TempDir);

impl Default for Load {
    fn default() -> Load {
        Load::new()
    }
}

impl Load {
    /// No project pack and no project item.
    pub fn new() -> Load {
        Load(tempfile::tempdir().expect("a temporary directory"))
    }

    /// Adds `pack` below `.forge/packs/`.
    pub fn pack(&self, pack: &Pack) -> &Load {
        pack.write_into(&self.0.path().join(".forge/packs"));
        self
    }

    /// Adds project items: the item files of `items` below `.forge/`, which has a pack's layout (no `pack.yaml`).
    pub fn items(&self, items: Pack) -> &Load {
        items.write_items(&self.0.path().join(".forge"));
        self
    }

    /// The bundled packs and these, loaded: every load issue when one is refused (02.51).
    pub fn catalog(&self) -> Result<Catalog, Issues> {
        self.catalog_with(&registry())
    }

    /// [`Load::catalog`] with the code of `registry`.
    #[expect(clippy::disallowed_methods, reason = "these tests are of the loader, and of crates below forge-project")]
    pub fn catalog_with(&self, registry: &Registry) -> Result<Catalog, Issues> {
        let inputs = Inputs {
            bundled: FileTree::bundled(),
            project: FileTree::project(self.0.path()).expect("the repository reads"),
            bundled_checks: BundledChecks::Trusted,
        };
        Catalog::load(&inputs, &Built { registry, grammars: &AstGrammars })
    }
}

impl LoadIssues for Load {
    #[track_caller]
    fn load_errors(&self) -> Vec<Value> {
        let issues = self.catalog().err().unwrap_or_else(|| panic!("the packs load"));
        issues.errors().map(|i| json!({"file": i.file, "pointer": i.pointer, "message": i.message})).collect()
    }

    #[track_caller]
    fn assert_loads(&self) -> &Load {
        self.catalog().unwrap_or_else(|issues| panic!("{issues}"));
        self
    }
}

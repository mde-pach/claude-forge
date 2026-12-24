//! A repository, its state root, and one bundled pack, [`PACK`], loaded beside them with its code: what the tests of this crate open a
//! Project on.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use forge_check::AstGrammars;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::{BundledChecks, Catalog, FileTree, Inputs};
use forge_project::{Project, Repository};
use forge_sdk::{Built, Registry};
use serde_json::Value;

/// The pack under test: a directory of packs reads as `packs/`, so one that is itself a pack reads, as the bundled
/// tree, as the pack `packs`. Only a bundled pack declares code (02.42).
pub(crate) const PACK: &str = "packs";

pub(crate) struct Repo {
    dir: tempfile::TempDir,
    pub(crate) world: World,
    pub(crate) catalog: Catalog,
    registry: Registry,
}

impl Repo {
    /// A repository without a commit; `pack`: the pack's files, by their path in it.
    #[expect(clippy::disallowed_methods, reason = "a test of the stages alone loads its own pack")]
    pub(crate) fn new(pack: &[(&str, Value)], registry: Registry) -> Repo {
        let dir = tempfile::tempdir().expect("tempdir");
        let vars: Vec<(OsString, OsString)> = vec![
            ("FORGE_HOME".into(), dir.path().join("cache").into_os_string()),
            ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
        ];
        let world = World::new(Env::from_vars(vars, Some(dir.path().to_path_buf()))).expect("a world");
        let files = dir.path().join(PACK);
        for (path, doc) in pack {
            write(&files.join(path), &doc.to_string());
        }
        let inputs = Inputs {
            bundled: FileTree::packs_dir(&files, PACK).expect("the pack"),
            project: FileTree::empty(),
            bundled_checks: BundledChecks::Full,
        };
        let catalog = Catalog::load(&inputs, &Built { registry: &registry, grammars: &AstGrammars })
            .unwrap_or_else(|e| panic!("the pack loads: {e:?}"));
        let repo = Repo { dir, world, catalog, registry };
        std::fs::create_dir_all(repo.root()).expect("the repository");
        repo.git(&["init", "-q"]);
        repo
    }

    pub(crate) fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        write(&self.root().join(path), text);
    }

    pub(crate) fn git(&self, args: &[&str]) {
        self.world.git.repo(self.root()).run(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    }

    pub(crate) fn project(&self) -> Project<'_> {
        let code = Built { registry: &self.registry, grammars: &AstGrammars };
        Project::case(&self.world, code, &self.catalog, &Repository::at(self.root()).expect("a repository"))
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("its directory");
    std::fs::write(path, text).expect("a file");
}

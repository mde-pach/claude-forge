//! A repository, its state root, and a pack `c` loaded beside them with its code: what the tests of this crate open a
//! Project on.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use forge_check::AstGrammars;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::{BundledChecks, Catalog, FileTree, Inputs};
use forge_project::Project;
use forge_sdk::{Built, Registry};
use serde_json::Value;

pub(crate) struct Repo {
    dir: tempfile::TempDir,
    pub(crate) world: World,
    pub(crate) catalog: Catalog,
    registry: Registry,
}

impl Repo {
    /// A repository without a commit; `pack`: the files of the pack `c`, by their path in it.
    #[expect(clippy::disallowed_methods, reason = "a test of the stages alone loads its own pack")]
    pub(crate) fn new(pack: &[(&str, Value)], registry: Registry) -> Repo {
        let dir = tempfile::tempdir().expect("tempdir");
        let vars: Vec<(OsString, OsString)> = vec![
            ("FORGE_HOME".into(), dir.path().join("cache").into_os_string()),
            ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
        ];
        let world = World::new(Env::from_vars(vars, Some(dir.path().to_path_buf()))).expect("a world");
        let packs = dir.path().join("packs");
        for (path, doc) in pack {
            write(&packs.join("c").join(path), &doc.to_string());
        }
        let inputs = Inputs {
            bundled: FileTree::packs_dir(&packs, "packs").expect("the pack"),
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
        Project::case(&self.world, code, &self.catalog, &self.root()).expect("a project")
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("its directory");
    std::fs::write(path, text).expect("a file");
}

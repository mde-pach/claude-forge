//! A change made while the session plan is built is one the next hook finds (09.20): the snapshot is saved with what
//! the stages read, never with what the files hold once it is built. No hook can be stopped half way through a build,
//! so the stages are built here, the files changed, and the snapshot taken.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use forge_check::AstGrammars;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::{BundledChecks, Catalog, FileTree, Inputs};
use forge_project::{Project, Snapshot, Stages};
use forge_sdk::{Built, Registry};
use serde_json::json;

/// A repository, its state root, and a pack loaded beside them: a pack `c` with a norm, active where `a.txt` says `on` or
/// `b.txt` exists.
struct Repo {
    dir: tempfile::TempDir,
    world: World,
    catalog: Catalog,
    registry: Registry,
}

impl Repo {
    #[expect(clippy::disallowed_methods, reason = "a test of the stages alone loads its own pack")]
    fn new() -> Repo {
        let dir = tempfile::tempdir().expect("tempdir");
        let vars: Vec<(OsString, OsString)> = vec![
            ("FORGE_HOME".into(), dir.path().join("cache").into_os_string()),
            ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
        ];
        let world = World::new(Env::from_vars(vars, Some(dir.path().to_path_buf()))).expect("a world");
        let pack = json!({
            "description": "The pack under test.",
            "when": {"any": [{"content": {"files": ["a.txt"], "pattern": "on"}}, {"files": ["b.*"]}]},
            "norms": [{"text": "Say it."}],
        });
        let registry = Registry::new();
        let packs = dir.path().join("packs");
        std::fs::create_dir_all(packs.join("c")).expect("the pack's directory");
        std::fs::write(packs.join("c/pack.yaml"), pack.to_string()).expect("the pack");
        let inputs = Inputs {
            bundled: FileTree::empty(),
            project: FileTree::packs_dir(&packs, "packs").expect("the pack reads"),
            bundled_checks: BundledChecks::Full,
        };
        let catalog = Catalog::load(&inputs, &Built { registry: &registry, grammars: &AstGrammars })
            .unwrap_or_else(|e| panic!("the pack loads: {e:?}"));
        let repo = Repo { dir, world, catalog, registry };
        std::fs::create_dir_all(repo.root()).expect("the repository");
        let git = Command::new("git").args(["init", "-q"]).current_dir(repo.root()).status().expect("git");
        assert!(git.success());
        repo.write("a.txt", "off\n");
        repo
    }

    fn root(&self) -> std::path::PathBuf {
        self.dir.path().join("repo")
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.root().join(path), text).expect("a file");
    }

    /// The snapshot a new process gets, `during` called once its stages are built.
    fn snapshot(&self, during: impl Fn(&Stages<'_, '_>)) -> Snapshot {
        let code = Built { registry: &self.registry, grammars: &AstGrammars };
        let root: &Path = &self.root();
        let project = Project::case(&self.world, code, &self.catalog, root).expect("a project");
        project.with(|stages| {
            during(stages);
            let session = stages.snapshot(&[]).expect("a snapshot");
            assert!(session.unsaved.is_none(), "{:?}", session.unsaved);
            session.snapshot
        })
    }
}

fn built(stages: &Stages<'_, '_>) {
    stages.plan().expect("a plan");
}

fn active(snapshot: &Snapshot) -> bool {
    snapshot.norms.iter().any(|n| n.pack == "c" && n.active)
}

#[test]
fn s09_20_i_a_forge_yaml_changed_during_a_build_is_not_saved_as_seen() {
    let repo = Repo::new();
    repo.write("forge.yaml", "decisions:\n  c/gone: {off: not here}\n");
    let first = repo.snapshot(|stages| {
        built(stages);
        repo.write("forge.yaml", "decisions: {}\n");
    });
    assert_eq!(first.notes.len(), 1, "built from the forge.yaml it read: {:?}", first.notes);
    assert!(repo.snapshot(|_| ()).notes.is_empty(), "the next hook reads the changed forge.yaml");
}

#[test]
fn s09_20_j_a_file_changed_during_a_build_is_not_saved_as_seen() {
    let repo = Repo::new();
    let first = repo.snapshot(|stages| {
        built(stages);
        repo.write("a.txt", "on\n");
    });
    assert!(!active(&first), "built from the file it read");
    assert!(active(&repo.snapshot(|_| ())), "the next hook reads the changed file");
}

#[test]
fn s09_20_k_a_file_added_during_a_build_is_not_saved_as_seen() {
    let repo = Repo::new();
    let first = repo.snapshot(|stages| {
        built(stages);
        repo.write("b.txt", "new\n");
    });
    assert!(!active(&first), "built from the files it listed");
    assert!(active(&repo.snapshot(|_| ())), "the next hook finds the new file");
}

//! A change made while the session plan is built is one the next hook finds (09.20): the snapshot is saved with what
//! the stages read, never with what the files hold once it is built. No hook can be stopped half way through a build,
//! so the stages are built here, the files changed, and the snapshot taken.

mod common;

use common::{PACK, Repo};
use forge_project::{Snapshot, Stages};
use forge_sdk::Registry;
use serde_json::json;

/// A pack with a norm, active where `a.txt` says `on` or `b.txt` exists.
fn repo() -> Repo {
    let pack = json!({
        "description": "The pack under test.",
        "when": {"any": [{"content": {"files": ["a.txt"], "pattern": "on"}}, {"files": ["b.*"]}]},
        "norms": [{"text": "Say it."}],
    });
    let repo = Repo::new(&[("pack.yaml", pack)], Registry::new());
    repo.write("a.txt", "off\n");
    repo
}

/// The snapshot a new process gets, `during` called once its stages are built.
fn snapshot(repo: &Repo, during: impl Fn(&Stages<'_, '_>)) -> Snapshot {
    repo.project().with(|stages| {
        during(stages);
        let session = stages.snapshot(&[]).expect("a snapshot");
        assert!(session.unsaved.is_none(), "{:?}", session.unsaved);
        session.snapshot
    })
}

fn built(stages: &Stages<'_, '_>) {
    stages.plan().expect("a plan");
}

fn active(snapshot: &Snapshot) -> bool {
    snapshot.norms.iter().any(|n| n.pack == PACK && n.active)
}

#[test]
fn s09_20_i_a_forge_yaml_changed_during_a_build_is_not_saved_as_seen() {
    let repo = repo();
    repo.write("forge.yaml", "decisions:\n  packs/gone: {off: not here}\n");
    let first = snapshot(&repo, |stages| {
        built(stages);
        repo.write("forge.yaml", "decisions: {}\n");
    });
    assert_eq!(first.notes.len(), 1, "built from the forge.yaml it read: {:?}", first.notes);
    assert!(snapshot(&repo, |_| ()).notes.is_empty(), "the next hook reads the changed forge.yaml");
}

#[test]
fn s09_20_j_a_file_changed_during_a_build_is_not_saved_as_seen() {
    let repo = repo();
    let first = snapshot(&repo, |stages| {
        built(stages);
        repo.write("a.txt", "on\n");
    });
    assert!(!active(&first), "built from the file it read");
    assert!(active(&snapshot(&repo, |_| ())), "the next hook reads the changed file");
}

#[test]
fn s09_20_k_a_file_added_during_a_build_is_not_saved_as_seen() {
    let repo = repo();
    let first = snapshot(&repo, |stages| {
        built(stages);
        repo.write("b.txt", "new\n");
    });
    assert!(!active(&first), "built from the files it listed");
    assert!(active(&snapshot(&repo, |_| ())), "the next hook finds the new file");
}

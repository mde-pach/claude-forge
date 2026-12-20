//! The one start of a server (06.115) bounds itself by the service's own start wait, never by how long a caller
//! waits: a caller that stops waiting first (the SessionStart hook, 09.29) leaves a start that goes on, is not
//! recorded as failed, and is used once the server answers.

use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use forge_core::world::World;
use forge_core::world::env::Env;
use forge_core::world::home::RepoId;
use forge_services::control;
use forge_services::lifecycle::State;
use forge_services::server::{Place, ServerName};
use forge_services::start::Starter;
use forge_services::types::service::fingerprint;

/// A stand-in for `forge serve types` that takes `delay` to come up, then answers `ping` and `stop` on `socket`
/// with `fingerprint`.
fn slow_server(at: &Path, socket: &Path, fingerprint: &str, delay: f64) {
    let script = format!(
        r#"#!/usr/bin/env python3
import json, os, socket, time
time.sleep({delay})
path = {socket:?}
os.makedirs(os.path.dirname(path), exist_ok=True)
try:
    os.unlink(path)
except FileNotFoundError:
    pass
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(path)
s.listen(8)
while True:
    c, _ = s.accept()
    line = c.makefile().readline()
    op = json.loads(line).get("op")
    if op == "ping":
        c.sendall((json.dumps({{"status": {{"pid": os.getpid(), "fingerprint": {fingerprint:?}}}}}) + "\n").encode())
        c.close()
    else:
        c.sendall(b"{{}}\n")
        c.close()
        os.unlink(path)
        break
"#,
        socket = socket.display().to_string(),
    );
    std::fs::write(at, script).expect("the fake server");
    std::fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("executable");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the one starter's own test places and makes it, as forge-project does")]
fn s09_29_b_a_start_slower_than_the_callers_wait_is_not_failed_and_is_used_once_it_answers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).expect("the repository");
    let vars: Vec<(OsString, OsString)> = vec![
        ("FORGE_HOME".into(), dir.path().join("cache").into_os_string()),
        ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
        ("TMPDIR".into(), dir.path().join("tmp").into_os_string()),
    ];
    let world = World::new(Env::from_vars(vars, Some(root.clone()))).expect("a world");
    let repo = RepoId::of_root(&root).expect("a repository id");
    let place = Place::of(&world.home, (&root, &repo), &ServerName::Types, &world.env.tmpdir()).expect("a place");
    let socket = place.socket.clone().expect("a socket");
    let wanted = fingerprint(&root);
    let forge = dir.path().join("forge");
    let wanted_text = serde_json::to_value(&wanted).expect("json");
    slow_server(&forge, &socket, wanted_text.as_str().expect("a string"), 2.0);
    let starter = Starter::of(&world, &forge);

    std::thread::scope(|s| {
        // the one starter, launched as the hook launches it, with the service's own start wait
        let start = s.spawn(|| starter.ensure(&ServerName::Types, &place, "the type service", &wanted));

        // the caller waits less than the server takes: nothing answers, and nothing is recorded as failed
        let until = Instant::now() + Duration::from_millis(500);
        while Instant::now() < until {
            assert!(control::ping(&socket, Duration::from_millis(100)).is_err(), "answered before it came up");
            std::thread::sleep(Duration::from_millis(100));
        }
        let status = starter.status(&place, "the type service");
        assert!(!matches!(status.state, State::Failed { .. } | State::GaveUp { .. }), "{status:?}");

        let started = start.join().expect("the starter").expect("the start went on and the server answered");
        assert_eq!(started.socket, socket);
    });

    // a second start right after is not refused, and uses the server that answers
    let again = starter.ensure(&ServerName::Types, &place, "the type service", &wanted).expect("not refused");
    assert_eq!(again.socket, socket);
    assert!(matches!(starter.status(&place, "the type service").state, State::Ready { .. }));
    control::stop(&socket, Duration::from_secs(2), Duration::from_secs(2), Duration::from_millis(50)).expect("stopped");
}

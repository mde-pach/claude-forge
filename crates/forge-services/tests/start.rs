//! The one start of a server (06.115) bounds itself by the service's own start wait, never by how long a caller
//! waits: a caller that stops waiting first (the SessionStart hook, 09.29) leaves a start that goes on, is not
//! recorded as failed, and is used once the server answers. And what gave up in one session is started again in the
//! next (06.118): the service by its starter, a language's server by the service that runs it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use forge_core::glob::Globs;
use forge_core::ids::ToolId;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_core::world::home::RepoId;
use forge_packs::model::tool_serve::Reads;
use forge_sdk::types::{
    DiagFile, FileChange, FileDiagnostics, Findings, LanguageClients, Match, RunningServer, ServerEntry, ServerError,
    ServerLaunch, TypeServer,
};
use forge_services::lifecycle::{Event, State, Supervisor};
use forge_services::policy::{SUPERVISION, WAITS};
use forge_services::server::{Fingerprint, Place};
use forge_services::start::{Starter, Wanted, record};
use forge_services::types::Request;
use forge_services::types::client::{self, Holder, TypesClient};
use forge_services::types::config::{Launched, ToolServer, TypesConfig};
use forge_services::types::service::{HostWorld, LanguageCode, fingerprint, serve};
use forge_services::{ServiceError, control};

/// A World whose home and temporary directory are under `dir`, and its repository, made there.
fn world(dir: &Path) -> (World, PathBuf) {
    let root = dir.join("repo");
    std::fs::create_dir_all(&root).expect("the repository");
    let vars: Vec<(OsString, OsString)> = vec![
        ("FORGE_HOME".into(), dir.join("cache").into_os_string()),
        ("PATH".into(), Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default()),
        ("TMPDIR".into(), dir.join("tmp").into_os_string()),
    ];
    (World::new(Env::from_vars(vars, Some(root.clone()))).expect("a world"), root)
}

/// Where the type service of the repository at `root` is.
#[expect(clippy::disallowed_methods, reason = "the services' own test places them, as forge-project does")]
fn place(world: &World, root: &Path) -> Place {
    let repo = RepoId::of_root(root).expect("a repository id");
    Place::of(&world.home, (root, &repo), &world.env.tmpdir())
}

/// The type service's fingerprint as it says it.
fn wanted(root: &Path) -> String {
    serde_json::to_value(fingerprint(root)).expect("json").as_str().expect("a string").to_owned()
}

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
#[expect(clippy::disallowed_methods, reason = "the one starter's own test makes it, as forge-project does")]
fn s09_29_b_a_start_slower_than_the_callers_wait_is_not_failed_and_is_used_once_it_answers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (world, root) = world(dir.path());
    let place = place(&world, &root);
    let socket = place.socket.clone();
    let forge = dir.path().join("forge");
    slow_server(&forge, &socket, &wanted(&root), 2.0);
    let fingerprint = fingerprint(&root);
    let wanted = Wanted { label: "the type service", fingerprint: &fingerprint, session: None };
    let starter = Starter::of(&world, &forge);

    std::thread::scope(|s| {
        // the one starter, launched as the hook launches it, with the service's own start wait
        let start = s.spawn(|| starter.ensure(&place, wanted));

        // the caller waits less than the server takes: nothing answers, and nothing is recorded as failed
        let until = Instant::now() + Duration::from_millis(500);
        while Instant::now() < until {
            assert!(control::ping(&socket, Duration::from_millis(100)).is_err(), "answered before it came up");
            std::thread::sleep(Duration::from_millis(100));
        }
        let status = starter.status(&place);
        assert!(!matches!(status.state, Some(State::Failed { .. } | State::GaveUp { .. })), "{status:?}");

        let started = start.join().expect("the starter").expect("the start went on and the server answered");
        assert_eq!(started.socket, socket);
    });

    // a second start right after is not refused, and uses the server that answers
    let again = starter.ensure(&place, wanted).expect("not refused");
    assert_eq!(again.socket, socket);
    assert!(matches!(starter.status(&place).state, Some(State::Ready { .. })));
    control::stop(&socket, Duration::from_secs(2), Duration::from_secs(2), Duration::from_millis(50)).expect("stopped");
}

/// A stand-in for `forge serve types` that answers its ready check and dies: each start is a line of `starts`.
fn crashing_server(at: &Path, socket: &Path, fingerprint: &str, starts: &Path) {
    let script = format!(
        r#"#!/usr/bin/env python3
import json, os, socket
open({starts:?}, "a").write("start\n")
path = {socket:?}
os.makedirs(os.path.dirname(path), exist_ok=True)
try:
    os.unlink(path)
except FileNotFoundError:
    pass
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(path)
s.listen(8)
c, _ = s.accept()
c.makefile().readline()
os.unlink(path)
c.sendall((json.dumps({{"status": {{"pid": os.getpid(), "fingerprint": {fingerprint:?}}}}}) + "\n").encode())
"#,
        socket = socket.display().to_string(),
        starts = starts.display().to_string(),
    );
    std::fs::write(at, script).expect("the fake server");
    std::fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("executable");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the one starter's own test makes it, as forge-project does")]
fn s06_118_a_a_type_service_that_gave_up_in_a_session_is_started_again_in_another() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (world, root) = world(dir.path());
    let place = place(&world, &root);
    let (forge, starts) = (dir.path().join("forge"), dir.path().join("starts"));
    crashing_server(&forge, &place.socket, &wanted(&root), &starts);
    let starter = Starter::of(&world, &forge);
    let start = |session: &str| client::start(&starter, &place, &[], Some(Holder::Session(session)));
    let started = || std::fs::read_to_string(&starts).expect("the starts").lines().count();
    let gave_up = |session: &str| {
        let r = start(session);
        assert!(matches!(r, Err(ServiceError::GaveUp { .. })), "{session}: {r:?}");
    };

    // the first start, then a restart for each crash found, up to the limit
    for _ in 0..=SUPERVISION.restart_limit {
        start("one").expect("started");
    }
    let limit = started();
    assert_eq!(limit, SUPERVISION.restart_limit + 1);
    gave_up("one");
    gave_up("one");
    assert_eq!(started(), limit, "started again in the session it gave up in");

    // a new session starts it, and it crashes again: it gives up there too, and stays off in the first
    start("two").expect("started in a new session");
    gave_up("two");
    gave_up("one");
    gave_up("two");
    assert_eq!(started(), limit + 1);
}

/// A language's `type-service` code whose server is gone as soon as it started; each start is counted.
#[derive(Debug, Default)]
struct Crashing(AtomicUsize);

/// A language's `type-service` code whose server takes this long to stop.
#[derive(Debug)]
struct SlowToStop(Duration);

impl LanguageCode for SlowToStop {
    fn start(&self, _: &str, _: &ServerLaunch, _: &dyn LanguageClients) -> Result<Box<dyn TypeServer>, ServerError> {
        Ok(Box::new(Synthetic { alive: true, stops_in: self.0 }))
    }
}

impl LanguageCode for Crashing {
    fn start(&self, _: &str, _: &ServerLaunch, _: &dyn LanguageClients) -> Result<Box<dyn TypeServer>, ServerError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Synthetic { alive: false, stops_in: Duration::ZERO }))
    }
}

/// A server that answers no question.
#[derive(Debug)]
struct Synthetic {
    alive: bool,
    stops_in: Duration,
}

impl RunningServer for Synthetic {
    fn describe(&self) -> String {
        "synthetic".to_owned()
    }
    fn alive(&self) -> bool {
        self.alive
    }
    fn stop(&mut self) {
        std::thread::sleep(self.stops_in);
    }
    fn changed(&mut self, _: &[FileChange]) {}
}

impl TypeServer for Synthetic {
    fn find(&mut self, _: &[Match]) -> Result<Findings, ServerError> {
        Err(ServerError::Failed("gone".to_owned()))
    }
    fn diagnose(&mut self, _: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        Err(ServerError::Failed("gone".to_owned()))
    }
    fn module_separator(&self) -> char {
        '.'
    }
    fn warm(&mut self, _: &Path) {}
}

/// Waits until the service on `socket` answers.
fn came_up(socket: &Path) {
    let until = Instant::now() + Duration::from_secs(10);
    while control::ping(socket, WAITS.ping).is_err() {
        assert!(Instant::now() < until, "the service did not come up");
        std::thread::sleep(WAITS.poll);
    }
}

fn synthetic() -> ToolId {
    ToolId::parse("synthetic").expect("a tool id")
}

/// A unit's configuration with one server, of the tool `synthetic`, which the code `synthetic` starts.
fn one_server(root: &Path) -> TypesConfig {
    let launched = Launched {
        command: vec!["synthetic".to_owned()],
        code: Some("synthetic".to_owned()),
        env: BTreeMap::new(),
        server: ServerEntry { name: "synthetic".to_owned(), reads: Reads::default() },
        settings: serde_json::Value::Null,
        initialization: serde_json::Value::Null,
        uninstalled: None,
    };
    let server = ToolServer {
        tool: synthetic(),
        label: "the synthetic server".to_owned(),
        launch: Ok(launched),
        lazy: false,
        folder: String::new(),
        key: Fingerprint::of(&serde_json::json!("server")),
    };
    TypesConfig {
        root: root.to_path_buf(),
        unit: String::new(),
        folder: String::new(),
        servers: BTreeMap::from([(synthetic(), server)]),
        environment: Globs::default(),
        packages: Vec::new(),
        files: Vec::new(),
        fingerprint: Fingerprint::of(&serde_json::json!("unit")),
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the service's own test runs it, as forge-project does")]
fn s06_118_b_a_language_s_server_that_gave_up_in_a_session_is_started_again_in_another() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (world, root) = world(dir.path());
    let place = place(&world, &root);
    let socket = place.socket.clone();
    let code = Crashing::default();
    let started = || code.0.load(Ordering::SeqCst);

    std::thread::scope(|s| {
        let service = s.spawn(|| serve(&place, HostWorld { world: &world, code: &code }));
        came_up(&socket);
        let client = TypesClient::new(&socket, "", WAITS);
        // each question finds the server gone; the answer says whether it was started again
        let ask = || format!("{:?}", client.diagnostics(&synthetic(), &[]));
        client.register("one").expect("registered");
        client.load(&one_server(&root)).expect("loaded");
        (0..SUPERVISION.restart_limit).for_each(|_| drop(ask()));
        let gave_up = (ask(), started());
        // the same session, at each of its Stops
        client.register("one").expect("registered");
        let same = (ask(), started());
        client.register("two").expect("registered");
        let new = (ask(), started());
        client.stop().expect("stopped");
        service.join().expect("the service").expect("it ended");

        let limit = SUPERVISION.restart_limit + 1;
        assert!(gave_up.0.contains("not started again"), "{gave_up:?}");
        assert_eq!(gave_up.1, limit);
        assert_eq!(same.1, limit, "started again in the session it gave up in: {same:?}");
        assert_eq!(new.1, limit + 1, "not started again in a new session: {new:?}");
    });
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the service's and the starter's own test, as forge-project does")]
fn s06_118_c_a_service_whose_last_session_left_is_no_crash_to_who_starts_it_while_its_servers_stop() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (world, root) = world(dir.path());
    let place = place(&world, &root);
    let socket = place.socket.clone();
    let next = dir.path().join("forge");
    slow_server(&next, &socket, &wanted(&root), 0.0);
    let starter = Starter::of(&world, &next);
    let fingerprint = fingerprint(&root);
    let asked = Wanted { label: "the type service", fingerprint: &fingerprint, session: None };
    let mut started = Supervisor::new("the type service");
    started.step(Event::Answering(fingerprint.clone()), world.clock.since_epoch());
    record(&world.home, &place).write(&Some(started)).expect("the record of its start");
    let code = SlowToStop(Duration::from_secs(1));

    std::thread::scope(|s| {
        let service = s.spawn(|| serve(&place, HostWorld { world: &world, code: &code }));
        came_up(&socket);
        let client = TypesClient::new(&socket, "", WAITS);
        client.register("one").expect("registered");
        client.load(&one_server(&root)).expect("loaded");
        client.ask(&Request::Unregister { session: "one".to_owned() }).expect("left");
        let mut found = Vec::new();
        while !service.is_finished() {
            found.push(starter.ensure(&place, asked).expect("one answers"));
        }
        service.join().expect("the service").expect("it ended");

        let said: Vec<_> = found.iter().flat_map(|r| &r.notes).collect();
        assert!(said.is_empty(), "{said:?}");
        let status = starter.status(&place);
        assert!(status.notes.is_empty(), "{status:?}");
        assert!(matches!(status.state, Some(State::Ready { .. })), "the next one runs on: {status:?}");
        let recorded = record(&world.home, &place).read().expect("a record").state;
        assert!(
            matches!(recorded, State::Ready { .. }),
            "the ended service changed its successor's record: {recorded:?}"
        );
        control::stop(&socket, WAITS.question, WAITS.socket_gone, WAITS.poll).expect("stopped");
    });
}

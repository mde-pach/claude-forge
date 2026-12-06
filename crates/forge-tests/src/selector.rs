//! `Selector`: a loopback capability selector for one test (chapter 05, "the selector"; R0 164). Tests never call
//! the real selector and never need its key: the harness serves the protocol the shipped selector configuration
//! names (`crates/forge-capabilities/data/selector.yaml`) on 127.0.0.1, answers each statement with the value the
//! test scripted, and records every request. The test's Forge is pointed at it through `<config>/selector.yaml`
//! (05.47; plain http is allowed on loopback), with a dummy key.
//!
//! A statement no script names is answered 0 (it does not hold). [`Selector::status`] and [`Selector::body`] make
//! every later answer a refusal or a body that is not an answer.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::paths;
use crate::project::Project;
use crate::release::{Request, read_request};
use crate::run::Run;

/// The selector configuration Forge ships, relative to the workspace root.
pub const SHIPPED_CONFIG: &str = "crates/forge-capabilities/data/selector.yaml";
/// The variable the loopback configuration reads its key from.
pub const KEY_VARIABLE: &str = "FORGE_TEST_SELECTOR_KEY";
/// The dummy key a test's Forge is given.
pub const DUMMY_KEY: &str = "sk-forge-test-loopback";
/// The path selector calls are posted to.
const CALL_PATH: &str = "/select";
/// The protocol the harness speaks.
const PROTOCOL: &str = "noul";

/// A value of the shipped selector configuration (`<field>: <value>` at the top level).
#[track_caller]
pub fn shipped(field: &str) -> String {
    let path = shipped_config_path();
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read the shipped selector configuration {}: {e}", path.display()));
    text.lines()
        .find_map(|line| {
            line.strip_prefix(&format!("{field}:")).map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string())
        })
        .unwrap_or_else(|| panic!("{} has no `{field}`", path.display()))
}

/// The shipped selector configuration's path.
pub fn shipped_config_path() -> PathBuf {
    paths::workspace_root().join(SHIPPED_CONFIG)
}

/// One scripted value: `statement` gets `value` (`None`: left out of the answer) when the call's request contains
/// `needle` (any request when `None`).
#[derive(Debug, Clone)]
struct Scripted {
    needle: Option<String>,
    statement: String,
    value: Option<f64>,
}

/// What the selector answers.
#[derive(Debug, Default)]
struct Script {
    values: Vec<Scripted>,
    status: Option<u16>,
    body: Option<String>,
}

impl Script {
    /// The value of `statement` for a call whose request is `request`: the last scripted one that matches, else 0.
    fn value(&self, request: &str, statement: &str) -> Option<f64> {
        self.values
            .iter()
            .rev()
            .find(|s| s.statement == statement && s.needle.as_deref().is_none_or(|n| request.contains(n)))
            .map_or(Some(0.0), |s| s.value)
    }

    /// The reply to `body`: status and body.
    fn reply(&self, body: &str) -> (u16, String) {
        if let Some(status) = self.status {
            return (status, String::new());
        }
        if let Some(text) = &self.body {
            return (200, text.clone());
        }
        let Ok(call) = serde_json::from_str::<Value>(body) else {
            return (400, String::new());
        };
        let request = call["state"]["user_message"].as_str().unwrap_or_default();
        let mut answers = Map::new();
        for (key, question) in call["questions"].as_object().into_iter().flatten() {
            let statement = question["instructions"]["statement"].as_str().unwrap_or_default();
            if let Some(v) = self.value(request, statement) {
                answers.insert(key.clone(), json!({ PROTOCOL: v }));
            }
        }
        (200, json!({ "answers": answers }).to_string())
    }
}

/// The loopback selector of one test: scripted answers, every request recorded.
pub struct Selector {
    /// `http://127.0.0.1:<port>`.
    pub url: String,
    requests: Arc<Mutex<Vec<Request>>>,
    script: Arc<Mutex<Script>>,
}

impl std::fmt::Debug for Selector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Selector {{ url: {} }}", self.url)
    }
}

impl Selector {
    /// Starts a loopback selector answering 0 to every statement. Panics when the shipped configuration names a
    /// protocol the harness does not speak.
    #[track_caller]
    pub fn start() -> Selector {
        let protocol = shipped("protocol");
        assert_eq!(protocol, PROTOCOL, "the harness's loopback selector speaks {PROTOCOL}, not {protocol}");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("cannot bind loopback: {e}"));
        let url = format!("http://{}", listener.local_addr().unwrap_or_else(|e| panic!("no local address: {e}")));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(Script::default()));
        let (seen, answering) = (Arc::clone(&requests), Arc::clone(&script));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(request) = read_request(&stream) else {
                    continue;
                };
                let (status, body) = if request.path == CALL_PATH {
                    answering.lock().unwrap_or_else(|e| e.into_inner()).reply(&request.body)
                } else {
                    (404, String::new())
                };
                seen.lock().unwrap_or_else(|e| e.into_inner()).push(request);
                let mut stream = stream;
                let _ = stream
                    .write_all(
                        format!(
                            "HTTP/1.1 {status} Scripted\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                             Connection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .and_then(|()| stream.flush());
            }
        });
        Selector { url, requests, script }
    }

    fn script(&self, f: impl FnOnce(&mut Script)) -> &Self {
        f(&mut self.script.lock().unwrap_or_else(|e| e.into_inner()));
        self
    }

    /// Answers `value` to `statement` in every call whose request (the digest's `user_message`) contains `needle`.
    pub fn answers(&self, needle: &str, statement: &str, value: f64) -> &Self {
        self.script(|s| {
            s.values.push(Scripted { needle: Some(needle.into()), statement: statement.into(), value: Some(value) });
        })
    }

    /// Answers `value` to `statement` in every call (a value outside 0 to 1 included).
    pub fn always(&self, statement: &str, value: f64) -> &Self {
        self.script(|s| s.values.push(Scripted { needle: None, statement: statement.into(), value: Some(value) }))
    }

    /// Leaves `statement` out of every answer.
    pub fn omits(&self, statement: &str) -> &Self {
        self.script(|s| s.values.push(Scripted { needle: None, statement: statement.into(), value: None }))
    }

    /// Answers every later call with HTTP `status` and no body.
    pub fn status(&self, status: u16) -> &Self {
        self.script(|s| s.status = Some(status))
    }

    /// Answers every later call with `body` (200).
    pub fn body(&self, body: &str) -> &Self {
        self.script(|s| s.body = Some(body.into()))
    }

    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The bodies of the selector calls so far, in order.
    pub fn calls(&self) -> Vec<String> {
        self.requests().into_iter().filter(|r| r.path == CALL_PATH).map(|r| r.body).collect()
    }

    /// The one selector call made, panicking when there is not exactly one.
    #[track_caller]
    pub fn one_call(&self) -> String {
        let calls = self.calls();
        assert_eq!(calls.len(), 1, "selector calls: {calls:#?}");
        calls.into_iter().next().unwrap_or_default()
    }

    /// Points `p`'s Forge at this selector: `<config>/selector.yaml` with this endpoint and the shipped model, the
    /// key read from [`KEY_VARIABLE`], which is set to [`DUMMY_KEY`] for every later run of `p`.
    pub fn configure(&self, p: &Project) -> &Self {
        write_selector_config(p, &format!("{}{CALL_PATH}", self.url), KEY_VARIABLE, 3000);
        p.env(KEY_VARIABLE, DUMMY_KEY);
        self
    }

    /// Consents on `p`'s machine to this selector with the dummy key: `forge apply --user --yes
    /// --capability-selector` (05.37, 05.39). Returns apply's run, which must succeed.
    #[track_caller]
    pub fn consent(&self, p: &Project) -> Run {
        self.configure(p);
        let run = p.forge_cmd().args(["apply", "--user", "--yes", "--capability-selector"]).run();
        run.success();
        assert!(
            p.selector_dir().join("consent").exists() && p.selector_dir().join("key").exists(),
            "apply --user --capability-selector stored no consent or key in {}\n{run:?}",
            p.selector_dir().display()
        );
        run
    }

    /// A project on a machine that consented to this selector, its packs applied: `pack`s are written, committed,
    /// and `forge apply --yes` runs after consent.
    #[track_caller]
    pub fn project(&self, packs: &[crate::Pack]) -> Project {
        let p = Project::new();
        p.file("README.txt", "A test project.\n");
        for pack in packs {
            p.pack(pack);
        }
        p.commit("init");
        self.consent(&p);
        p.forge(["apply", "--yes"]).success();
        p.commit("apply");
        p
    }
}

/// Writes a selector configuration `<config>/selector.yaml` (05.47) that replaces the shipped one: the shipped
/// protocol and model, `endpoint`, the key read from `key_variable`, and `timeout_ms`.
#[track_caller]
pub fn write_selector_config(p: &Project, endpoint: &str, key_variable: &str, timeout_ms: u64) {
    let dir = p.config_root();
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    let path = dir.join("selector.yaml");
    fs::write(
        &path,
        format!(
            "protocol: {}\nendpoint: {endpoint}\nmodel: {}\nkey_variable: {key_variable}\ntimeout_ms: {timeout_ms}\n",
            shipped("protocol"),
            shipped("model")
        ),
    )
    .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}

/// The capability log's decision lines (05.48) as `(session, capability id, values, selected)`.
pub fn decisions(log: &str) -> Vec<Decision> {
    log.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                [_, session, "decision", id, values, outcome] => Some(Decision {
                    session: (*session).to_string(),
                    capability: (*id).to_string(),
                    values: values.split(',').map(str::to_string).collect(),
                    selected: *outcome == "selected",
                }),
                _ => None,
            }
        })
        .collect()
}

/// One decision line of the capability log.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// The session id.
    pub session: String,
    /// The capability id.
    pub capability: String,
    /// One value per statement, in order (`-` for one the answer left out).
    pub values: Vec<String>,
    /// `selected` (true) or `not-selected`.
    pub selected: bool,
}

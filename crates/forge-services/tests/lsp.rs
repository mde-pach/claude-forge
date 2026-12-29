//! What a language server says by itself (06.174): the diagnostics it announces answer for it where it is not asked them,
//! and none is called clean while it says that it works.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::model::support::ServedAsk;
use forge_packs::model::tool_serve::Reads;
use forge_sdk::lsp::Lsp;
use forge_sdk::types::{RunningServer as _, ServerEntry, ServerLaunch};
use forge_services::rpc::Clients;
use serde_json::Value;

/// A server that finds a TODO, in the way its argument names. It announces what it finds, or answers what it is asked:
/// - `pushes`, `answers`: only once its work ends; it says that it works, and at first that there is nothing;
/// - `corrects`: announces that there is nothing, then what it finds, and says of no work;
/// - `adds`: announces one finding, then all it finds, and says of no work;
/// - `registers`: says after its start that it is asked;
/// - `closes`: announces at once, after it says again what it said of the document closed before;
/// - `flickers`: says around each answer that it works;
/// - `streams`: gives the whole repository's findings as partial results, says that its work ended, then answers with the
///   last of them; `holds`: answers only when it is asked again (Pyright);
/// - `stuck`: never ends its work; `silent`: never announces.
const SERVER: &str = r#"
import json, sys, threading, time
how, text, last, done = sys.argv[1], {}, {}, threading.Event()
pushes = how in ("pushes", "corrects", "registers", "silent", "closes", "adds")
if how not in ("pushes", "answers", "corrects"): done.set()
lock = threading.Lock()
def send(m):
    body = json.dumps({"jsonrpc": "2.0", **m}).encode()
    with lock:
        sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        sys.stdout.buffer.flush()
def found(uri, times=1):
    at = {"line": 0, "character": 0}
    todo = done.is_set() and "TODO" in text[uri]
    return [{"range": {"start": at, "end": at}, "message": "a TODO"}] * times if todo else []
def announce(uri, version, times=1):
    send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": version, "diagnostics": found(uri, times)}})
def progress(kind):
    send({"method": "$/progress", "params": {"token": 1, "value": {"kind": kind, "title": "indexing"}}})
def work(uri, version):
    time.sleep(0.3)
    done.set()
    if pushes:
        announce(uri, version)
        # one of an earlier text comes after it
        announce(uri, 0)
    if how != "corrects": progress("end")
def answer(m, result):
    if how == "flickers": progress("begin")
    send({"id": m["id"], "result": result})
    if how == "flickers": threading.Timer(0.05, progress, ("end",)).start()
while True:
    size = 0
    while (line := sys.stdin.buffer.readline().strip()):
        if line.lower().startswith(b"content-length:"): size = int(line.split(b":")[1])
    if not size: break
    m = json.loads(sys.stdin.buffer.read(size))
    method, params = m.get("method"), m.get("params") or {}
    if method == "initialize":
        can = {"textDocumentSync": {"openClose": True, "change": 1, "save": True}}
        if not pushes: can["diagnosticProvider"] = {}
        send({"id": m["id"], "result": {"capabilities": can}})
    elif method in ("textDocument/didOpen", "textDocument/didChange"):
        doc = params["textDocument"]
        text[doc["uri"]] = doc.get("text") or params["contentChanges"][0]["text"]
        if how == "stuck": progress("begin")
        if how == "adds":
            announce(doc["uri"], doc["version"])
            threading.Timer(0.2, announce, (doc["uri"], doc["version"], 2)).start()
        if how == "closes":
            if method.endswith("Open") and last: send(last)
            announce(doc["uri"], doc["version"])
            last = {"method": "textDocument/publishDiagnostics", "params": {"uri": doc["uri"], "version": doc["version"], "diagnostics": found(doc["uri"])}}
        if not done.is_set():
            if how != "corrects": progress("begin")
            threading.Thread(target=work, args=(doc["uri"], doc["version"]), daemon=True).start()
        if how in ("pushes", "corrects") and method.endswith("Open"): announce(doc["uri"], doc["version"])
    elif method == "initialized" and how == "registers":
        asked = {"registrations": [{"id": "d", "method": "textDocument/diagnostic"}]}
        send({"id": "r", "method": "client/registerCapability", "params": asked})
    elif method == "textDocument/didSave" and how in ("pushes", "corrects"):
        # a version that the client showed before this one says nothing of it
        uri = params["textDocument"]["uri"]
        send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": 0, "diagnostics": []}})
        if done.is_set(): announce(uri, 9)
    elif method == "textDocument/diagnostic":
        answer(m, {"kind": "full", "items": found(params["textDocument"]["uri"])})
    elif method == "workspace/diagnostic":
        whole = [{"uri": u, "kind": "full", "items": found(u)} for u in text]
        def tell(token, value): send({"method": "$/progress", "params": {"token": params[token], "value": value}})
        if how == "holds" and last: send({"id": last, "result": {"items": []}})
        if how in ("streams", "holds"):
            tell("workDoneToken", {"kind": "begin", "title": ""})
            tell("partialResultToken", {"items": whole if how == "holds" else whole[:1]})
            tell("workDoneToken", {"kind": "end"})
        if how == "holds": last = m["id"]
        elif how == "streams": threading.Timer(0.8, answer, (m, {"items": whole[1:]})).start()
        else: answer(m, {"items": whole})
    elif "id" in m: send({"id": m["id"], "result": None})
"#;

/// The messages of `file` in the server's answer.
fn messages(lsp: &mut Lsp, file: &Path) -> Vec<String> {
    asked(lsp, ServedAsk::DocumentDiagnostic, file).expect("an answer")
}

/// The messages in the server's answer to `ask`, if it gives one.
fn asked(lsp: &mut Lsp, ask: ServedAsk, file: &Path) -> Option<Vec<String>> {
    let answer = lsp.served_files(ask, &[file.to_path_buf()], &[], &AtomicBool::new(false)).ok()?;
    let text = |d: &Value| d["message"].as_str().unwrap_or_default().to_owned();
    Some(answer.iter().flat_map(|f| f.items.iter().map(text)).collect())
}

/// The server, started on a repository, which is given with it.
fn started(how: &str) -> (tempfile::TempDir, PathBuf, Lsp) {
    let dir = tempfile::tempdir().expect("a folder");
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).expect("the repository");
    let path = Env::from_process().get_os("PATH").map(OsString::from).unwrap_or_default();
    let vars = vec![("FORGE_HOME".into(), dir.path().join("home").into_os_string()), ("PATH".into(), path)];
    let world = World::new(Env::from_vars(vars, Some(root.clone()))).expect("a world");
    let launch = ServerLaunch {
        root: root.clone(),
        folder: root.clone(),
        unit: String::new(),
        command: ["python3", "-c", SERVER, how].map(str::to_owned).to_vec(),
        env: BTreeMap::new(),
        server: ServerEntry { name: "synthetic".to_owned(), reads: Reads::default() },
        settings: Value::Null,
        initialization: Value::Null,
        uninstalled: None,
        log: dir.path().join("log"),
        files: Vec::new(),
    };
    let lsp = Lsp::start(&launch, &Clients(&world.proc)).expect("a server");
    (dir, root, lsp)
}

#[test]
fn s06_174_a_file_is_not_called_clean_while_the_server_works() {
    for how in ["pushes", "answers", "corrects", "registers", "flickers"] {
        let (_dir, root, mut lsp) = started(how);
        let file = root.join("a b.txt");
        std::fs::write(&file, "TODO\n").expect("a file");

        assert_eq!(messages(&mut lsp, &file), ["a TODO"], "{how}");
        // shown as it is already: what was announced holds
        assert_eq!(messages(&mut lsp, &file), ["a TODO"], "{how}");

        std::fs::write(&file, "done\n").expect("a file");
        assert_eq!(messages(&mut lsp, &file), [""; 0], "{how}");
        lsp.stop();
    }
}

#[test]
fn s06_174_e_a_finding_announced_first_is_not_all_of_them() {
    let (_dir, root, mut lsp) = started("adds");
    let file = root.join("a.txt");
    for (text, found) in [("TODO\n", vec!["a TODO"; 2]), ("done\n", vec![]), ("TODO again\n", vec!["a TODO"; 2])] {
        std::fs::write(&file, text).expect("a file");
        assert_eq!(messages(&mut lsp, &file), found, "{text}");
    }
    lsp.stop();
}

#[test]
fn s06_174_d_what_is_said_of_a_closed_document_says_nothing_of_the_one_shown_after() {
    let (_dir, root, mut lsp) = started("closes");
    let file = root.join("a.txt");
    for text in ["TODO\n", "done\n"] {
        std::fs::write(&file, text).expect("a file");
        messages(&mut lsp, &file);
    }
    lsp.close(&file);
    std::fs::write(&file, "TODO\n").expect("a file");

    assert_eq!(messages(&mut lsp, &file), ["a TODO"]);
    lsp.stop();
}

#[test]
fn s06_174_b_the_whole_repository_is_asked_once_the_work_ends() {
    let (_dir, root, mut lsp) = started("answers");
    let file = root.join("a.txt");
    std::fs::write(&file, "TODO\n").expect("a file");
    lsp.show(&file, "TODO\n");

    let found = asked(&mut lsp, ServedAsk::WorkspaceDiagnostic, &file);

    assert_eq!(found, Some(vec!["a TODO".to_owned()]));
    lsp.stop();
}

#[test]
fn s06_179_what_is_streamed_of_the_whole_repository_is_taken_from_a_server_that_holds_its_answer() {
    for how in ["streams", "holds"] {
        let (_dir, root, mut lsp) = started(how);
        for name in ["a.txt", "b.txt"] {
            lsp.show(&root.join(name), "TODO\n");
        }
        for _ in 0..2 {
            let found = asked(&mut lsp, ServedAsk::WorkspaceDiagnostic, &root.join("a.txt"));
            assert_eq!(found, Some(vec!["a TODO".to_owned(); 2]), "{how}");
        }
        // known to hold its answers: the end of its work is waited for, nothing more
        let again = Instant::now();
        asked(&mut lsp, ServedAsk::WorkspaceDiagnostic, &root.join("a.txt"));
        assert!(how == "streams" || again.elapsed() < Duration::from_millis(400), "holds: {:?}", again.elapsed());
        lsp.stop();
    }
}

#[test]
fn s06_174_c_a_server_that_does_not_settle_is_waited_for_once() {
    for how in ["stuck", "silent"] {
        let (_dir, root, mut lsp) = started(how);
        let file = root.join("a.txt");
        std::fs::write(&file, "done\n").expect("a file");

        // who asked has gone: no wait, and nothing is known of the server
        let gone =
            lsp.served_files(ServedAsk::DocumentDiagnostic, std::slice::from_ref(&file), &[], &AtomicBool::new(true));
        assert!(gone.is_err(), "{how}");
        assert_eq!(asked(&mut lsp, ServedAsk::DocumentDiagnostic, &file), None, "{how}");

        let again = Instant::now();
        assert_eq!(asked(&mut lsp, ServedAsk::DocumentDiagnostic, &file), None, "{how}");
        assert!(again.elapsed() < Duration::from_secs(1), "{how}: waited for again");
        lsp.stop();
    }
}

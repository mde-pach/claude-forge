//! What a language server says by itself (06.174): the diagnostics it announces answer for it where it is not asked them,
//! and none is called clean while it says that it works.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::model::support::ServedAsk;
use forge_packs::model::tool_serve::Reads;
use forge_sdk::lsp::Lsp;
use forge_sdk::types::{RunningServer as _, ServerEntry, ServerLaunch};
use forge_services::rpc::Clients;
use serde_json::Value;

/// A server that finds a TODO only once its work ends: it says that it works, and at first that there is nothing. It
/// announces (`pushes`), or answers what it is asked.
const SERVER: &str = r#"
import json, sys, threading, time
pushes, text, done = sys.argv[1] == "pushes", {}, threading.Event()
lock = threading.Lock()
def send(m):
    body = json.dumps({"jsonrpc": "2.0", **m}).encode()
    with lock:
        sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        sys.stdout.buffer.flush()
def found(uri):
    at = {"line": 0, "character": 0}
    todo = done.is_set() and "TODO" in text[uri]
    return [{"range": {"start": at, "end": at}, "message": "a TODO"}] if todo else []
def announce(uri, version):
    send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": version, "diagnostics": found(uri)}})
def progress(kind):
    send({"method": "$/progress", "params": {"token": 1, "value": {"kind": kind, "title": "indexing"}}})
def work(uri, version):
    time.sleep(0.5)
    done.set()
    if pushes: announce(uri, version)
    progress("end")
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
        if not done.is_set():
            progress("begin")
            threading.Thread(target=work, args=(doc["uri"], doc["version"]), daemon=True).start()
        if pushes and method.endswith("Open"): announce(doc["uri"], doc["version"])
    elif method == "textDocument/didSave" and pushes:
        # a version that the client showed before this one says nothing of it
        uri = params["textDocument"]["uri"]
        send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": 0, "diagnostics": []}})
        if done.is_set(): announce(uri, 9)
    elif method == "textDocument/diagnostic":
        send({"id": m["id"], "result": {"kind": "full", "items": found(params["textDocument"]["uri"])}})
    elif "id" in m: send({"id": m["id"], "result": None})
"#;

/// The messages of `file` in the server's answer.
fn messages(lsp: &mut Lsp, file: &Path) -> Vec<String> {
    let files = [file.to_path_buf()];
    let answer = lsp.served_files(ServedAsk::DocumentDiagnostic, &files, &[]).expect("an answer");
    let text = |d: &Value| d["message"].as_str().unwrap_or_default().to_owned();
    answer.iter().flat_map(|f| f.items.iter().map(text)).collect()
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
    for how in ["pushes", "answers"] {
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

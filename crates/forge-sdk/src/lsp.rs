//! The Language Server Protocol, for any server a tool file declares (06.155): started and initialized as its entry
//! says, its `workspace/configuration` answered from the entry's rendered `configuration`, documents shown to it in
//! memory, and every file's diagnostics asked. It knows the protocol, never a tool: a language's `type-service` code
//! builds its code questions on it, and a server without code answers only its served operations with it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use forge_core::file_uri::{path_of, uri};
use forge_packs::model::support::ServedAsk;
use serde_json::{Value, json};

use crate::position::Pos;
use crate::types::{
    Asked, Change, DiagFile, DiagSeverity, Diagnostic, FileChange, FileDiagnostics, Findings, Incoming, JsonRpc,
    LanguageClients, LanguageConnection, Listener, Match, Pending, RunningServer, ServedFile, ServerEntry, ServerError,
    ServerLaunch, TypeServer, Wire,
};

/// What a server says by itself (06.174).
#[derive(Default)]
struct Said {
    /// The diagnostics it announced last for each file, since the file was last shown, with the version it read.
    announced: HashMap<PathBuf, (Option<i64>, Vec<Value>)>,
    /// The work it says is under way, by its token.
    working: HashSet<String>,
    /// When it last announced something, or said something of its work.
    heard: Option<Instant>,
    /// It registered that it is asked the diagnostics of a file.
    asked: bool,
    /// It did not settle in the time it had once: it is waited for no more.
    late: bool,
}

/// LSP's messages, and what the server says by itself in them, with what wakes who waits for it.
struct Hearing(JsonRpc, Arc<(Mutex<Said>, Condvar)>);

impl Wire for Hearing {
    fn message(&self, id: i64, method: &str, params: Value, awaited: bool) -> Value {
        self.0.message(id, method, params, awaited)
    }

    fn incoming(&self, msg: &Value) -> Incoming {
        let (params, mut said) = (&msg["params"], self.1.0.lock().unwrap_or_else(PoisonError::into_inner));
        match msg["method"].as_str().unwrap_or_default() {
            "textDocument/publishDiagnostics" => {
                if let Some(file) = params["uri"].as_str() {
                    said.heard = Some(Instant::now());
                    let (file, version) = (path_of(file), params["version"].as_i64());
                    // what it says of an earlier text may come after what it says of this one
                    let earlier = |(read, _): &(Option<i64>, _)| version.is_some() && version < *read;
                    if !said.announced.get(&file).is_some_and(earlier) {
                        said.announced.insert(file, (version, list(&params["diagnostics"])));
                    }
                }
            }
            // what is said of Forge's own question is no other work
            "$/progress" if params["token"] != json!(OWN_WORK) => {
                said.heard = Some(Instant::now());
                let token = params["token"].to_string();
                match params["value"]["kind"].as_str() {
                    Some("begin") => said.working.insert(token),
                    Some("end") => said.working.remove(&token),
                    _ => false,
                };
            }
            "client/registerCapability" => {
                said.asked |= list(&params["registrations"]).iter().any(|r| r["method"] == json!(DIAGNOSTIC));
            }
            _ => {}
        }
        self.1.1.notify_all();
        self.0.incoming(msg)
    }
}

/// How long what a server says by itself is waited for, and whether who asked still waits.
struct Wait<'g> {
    until: Instant,
    gone: &'g AtomicBool,
}

/// A started language server, with the documents it was shown: their versions and the hashes of their texts.
pub struct Lsp {
    conn: Box<dyn LanguageConnection>,
    info: Value,
    name: String,
    server: ServerEntry,
    /// The repository, and its URI (the workspace folder's).
    root: (PathBuf, String),
    versions: HashMap<String, (i64, u64)>,
    /// The last version given. Every text shown has the next one, whatever its file, so what the server still says of a
    /// document closed since reads an earlier one.
    version: i64,
    /// What it says by itself, and what wakes who waits for it.
    said: Arc<(Mutex<Said>, Condvar)>,
}

impl Lsp {
    /// Starts and initializes the server `launch` resolved, its `workspace/configuration` answered by section from
    /// the launch's settings.
    pub fn start(launch: &ServerLaunch, clients: &dyn LanguageClients) -> Result<Lsp, ServerError> {
        let server = &launch.server;
        let name = server.name.clone();
        let configuration = launch.settings.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone()));
        let wire = JsonRpc { configuration: configuration.collect(), folder: launch.folder.clone() };
        let root = uri(&launch.root);
        let mut params = json!({
            "processId": std::process::id(),
            "rootUri": uri(&launch.folder),
            "workspaceFolders": [wire.folder()],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "textDocument": capabilities(),
                "window": {"workDoneProgress": true},
                "workspace": {"configuration": true, "workspaceFolders": true},
            },
        });
        if launch.initialization.as_object().is_some_and(|o| !o.is_empty()) {
            params["initializationOptions"] = launch.initialization.clone();
        }
        // why it did not start is said once, by the type service, which names the server
        let said = Arc::<(Mutex<Said>, Condvar)>::default();
        let conn = clients.start(launch, Box::new(Hearing(wire, said.clone())))?;
        let info = conn.request("initialize", params).wait()?;
        conn.notify("initialized", json!({}));
        let root = (launch.root.clone(), root);
        Ok(Lsp { conn, info, name, server: server.clone(), root, versions: HashMap::new(), version: 0, said })
    }

    /// Sends a request.
    pub fn request(&self, method: &str, params: Value) -> Pending {
        self.conn.request(method, params)
    }

    /// Sends a notification.
    pub fn notify(&self, method: &str, params: Value) {
        self.conn.notify(method, params);
    }

    /// Hands each notification it sends from now on to `listener` too, until the listener returns `false`.
    pub fn listen(&self, listener: Listener) {
        self.conn.listen(listener);
    }

    /// Its `initialize` answer.
    pub fn info(&self) -> &Value {
        &self.info
    }

    /// Makes it see `text` as the content of `file`, in memory only.
    pub fn show(&mut self, file: &Path, text: &str) {
        let u = uri(file);
        self.version += 1;
        let v = self.version;
        let opened = self.versions.insert(u.clone(), (v, hash(text))).is_none();
        self.said.0.lock().unwrap_or_else(PoisonError::into_inner).announced.remove(&path_of(&u));
        if opened {
            let language = language_id(&self.server, (&self.root.0, file));
            self.conn.notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": u, "languageId": language, "version": v, "text": text}}),
            );
        } else {
            self.conn.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": u, "version": v}, "contentChanges": [{"text": text}]}),
            );
        }
    }

    /// Makes it read `file` from disk again.
    pub fn close(&mut self, file: &Path) {
        let u = uri(file);
        if self.versions.remove(&u).is_some() {
            self.conn.notify("textDocument/didClose", json!({"textDocument": {"uri": u}}));
        }
    }

    /// Whether what it has for `file` is `text`, shown to it.
    pub fn shows(&self, file: &Path, text: &str) -> bool {
        self.versions.get(&uri(file)).is_some_and(|(_, h)| *h == hash(text))
    }

    /// Makes it see `file` as it is on disk: shown when it was not, or was shown another text; left as it is
    /// otherwise.
    fn sync(&mut self, file: &Path) -> Result<(), ServerError> {
        let bytes = std::fs::read(file).map_err(|e| ServerError::Failed(format!("{}: {e}", file.display())))?;
        let text = String::from_utf8_lossy(&bytes);
        if !self.shows(file, &text) {
            self.show(file, &text);
            self.saved(file, &text);
        }
        Ok(())
    }

    /// The text it was shown of `file` is the one on disk: said to a server that asks to know.
    fn saved(&self, file: &Path, text: &str) {
        let save = &self.info["capabilities"]["textDocumentSync"]["save"];
        if save.is_object() || *save == json!(true) {
            let mut params = json!({"textDocument": {"uri": uri(file)}});
            if save["includeText"] == json!(true) {
                params["text"] = json!(text);
            }
            self.conn.notify("textDocument/didSave", params);
        }
    }

    /// What `ready` takes of what it says by itself, once it says that no work is under way: waited for while `wait`
    /// says, and no more once that was not enough.
    fn settled<T>(&self, wait: &Wait<'_>, ready: impl Fn(&Said) -> Option<T>) -> Result<T, ServerError> {
        let (said, news) = &*self.said;
        let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(found) = said.working.is_empty().then(|| ready(&said)).flatten() {
                return Ok(found);
            }
            if !self.conn.alive() {
                return Err(ServerError::Failed("the language server exited".to_owned()));
            }
            let left = wait.until.saturating_duration_since(Instant::now());
            said.late |= left.is_zero();
            if said.late || wait.gone.load(Ordering::SeqCst) {
                return Err(ServerError::Failed("the language server did not end its work in time".to_owned()));
            }
            said = news.wait_timeout(said, LOOKS_AGAIN.min(left)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Whether `file` was shown.
    fn is_open(&self, file: &Path) -> bool {
        self.versions.contains_key(&uri(file))
    }

    /// The diagnostics `ask` gives (06.155): every file's (`workspace/diagnostic`), or `files`' (absolute) one by
    /// one (`textDocument/diagnostic`); each of `overlay`'s files (absolute) read as its text, then as it was again
    /// after (06.156). A file asked one by one is a document, so it is shown as on disk and stays shown, as in an
    /// editor: the next ask re-sends only the files whose text changed.
    pub fn served_files(
        &mut self,
        ask: ServedAsk,
        files: &[PathBuf],
        overlay: &[(PathBuf, String)],
        gone: &AtomicBool,
    ) -> Result<Vec<ServedFile>, ServerError> {
        let asked = |f: &Path| ask.per_file() && files.iter().any(|a| a == f);
        // the overlay's files, and whether each stays shown after: one asked, or shown before
        let shown: Vec<(PathBuf, bool)> = overlay
            .iter()
            .map(|(file, text)| {
                let stays = asked(file) || self.is_open(file);
                self.show(file, text);
                (file.clone(), stays)
            })
            .collect();
        let synced: Result<(), ServerError> = files
            .iter()
            .filter(|f| ask.per_file() && !overlay.iter().any(|(o, _)| o == *f))
            .try_for_each(|f| self.sync(f));
        let wait = &Wait { until: Instant::now() + self.conn.patience(), gone };
        let answer = synced.and_then(|()| match ask {
            ServedAsk::WorkspaceDiagnostic => self.pulled(wait, |_| false, || self.workspace()),
            ServedAsk::DocumentDiagnostic => self.asked(files, wait),
            ServedAsk::Formatting => self.formatted(files, overlay),
        });
        for (file, stays) in shown {
            if !stays || self.sync(&file).is_err() {
                self.close(&file);
            }
        }
        answer
    }

    /// Every file's diagnostics (`workspace/diagnostic`).
    fn workspace(&self) -> Result<Vec<ServedFile>, ServerError> {
        // A server may hold the request while nothing changed from the results the client says it has (LSP 3.17
        // long-polling); one result it cannot have given, for the workspace folder, is always a change to report.
        let held = [json!({"uri": self.root.1, "value": "forge"})];
        let answer = self
            .request("workspace/diagnostic", json!({"previousResultIds": held, "workDoneToken": OWN_WORK}))
            .wait()?;
        Ok(list(&answer["items"])
            .iter()
            .filter_map(|item| {
                let path = path_of(item["uri"].as_str()?);
                Some(ServedFile { path, items: list(&item["items"]).to_vec(), formatted: None })
            })
            .collect())
    }

    /// What `method` answers about each of `files`, the requests sent at once: each file's document, and `params`.
    fn each<'f>(
        &self,
        method: &str,
        params: &Value,
        files: &'f [PathBuf],
    ) -> Result<Vec<(&'f PathBuf, Value)>, ServerError> {
        let send = |f: &'f PathBuf| {
            let mut params = params.clone();
            params["textDocument"] = json!({"uri": uri(f)});
            (f, self.request(method, params))
        };
        let pending: Vec<_> = files.iter().map(send).collect();
        pending.into_iter().map(|(f, p)| Ok((f, p.wait()?))).collect()
    }

    /// Each file's diagnostics: asked of it, or, of a server that is not asked them, those it announces for the text
    /// it was shown. That it has none is taken once it is quiet: it may announce what it has read so far (06.174).
    fn asked(&self, files: &[PathBuf], wait: &Wait<'_>) -> Result<Vec<ServedFile>, ServerError> {
        let served = |f: &PathBuf, items: Vec<Value>| ServedFile { path: f.clone(), items, formatted: None };
        if self.info["capabilities"]["diagnosticProvider"].is_null() {
            let announced = self.settled(wait, |said| {
                let quiet = said.heard.is_some_and(|at| at.elapsed() >= QUIET);
                let of = |f: &PathBuf| {
                    let shown = self.versions.get(&uri(f)).map(|(version, _)| *version);
                    let (read, items) = said.announced.get(&path_of(&uri(f)))?;
                    let last = (read.is_none() || *read >= shown) && (quiet || !items.is_empty());
                    last.then(|| served(f, items.clone()))
                };
                if said.asked { Some(None) } else { files.iter().map(of).collect::<Option<Vec<_>>>().map(Some) }
            })?;
            if let Some(announced) = announced {
                return Ok(announced);
            }
        }
        let ask = || {
            let answers = self.each(DIAGNOSTIC, &json!({"workDoneToken": OWN_WORK}), files)?;
            Ok(answers.into_iter().map(|(f, a)| served(f, list(&a["items"]))).collect())
        };
        self.pulled(wait, |answer| answer.iter().all(|f| !f.items.is_empty()), ask)
    }

    /// What it answers to `ask`, once its work has ended; asked once more when it said meanwhile that it works,
    /// unless what it found calls no file clean (06.174).
    fn pulled(
        &self,
        wait: &Wait<'_>,
        none_clean: impl Fn(&[ServedFile]) -> bool,
        ask: impl Fn() -> Result<Vec<ServedFile>, ServerError>,
    ) -> Result<Vec<ServedFile>, ServerError> {
        self.settled(wait, |_| Some(()))?;
        let answer = ask()?;
        let works = !self.said.0.lock().unwrap_or_else(PoisonError::into_inner).working.is_empty();
        if !works || none_clean(&answer) {
            return Ok(answer);
        }
        self.settled(wait, |_| Some(()))?;
        ask()
    }

    /// Each file's text as the server formats it: its edits applied to the text it was shown (`overlay`'s, else the
    /// disk's); given only where the text changes.
    fn formatted(&self, files: &[PathBuf], overlay: &[(PathBuf, String)]) -> Result<Vec<ServedFile>, ServerError> {
        let params = json!({"options": {"tabSize": 4, "insertSpaces": true}});
        let formatted = |(f, edits): (&PathBuf, Value)| {
            let text = match overlay.iter().find(|(o, _)| o == f) {
                Some((_, t)) => t.clone(),
                None => std::fs::read_to_string(f).map_err(|e| ServerError::Failed(format!("{}: {e}", f.display())))?,
            };
            let formatted = edited(&text, &list(&edits)).filter(|t| *t != text);
            Ok(ServedFile { path: f.clone(), items: Vec::new(), formatted })
        };
        self.each("textDocument/formatting", &params, files)?.into_iter().map(formatted).collect()
    }
}

/// How often a wait for what a server says looks whether the server still runs.
const LOOKS_AGAIN: Duration = Duration::from_millis(100);
/// How long a server says nothing before what it announced is all it has.
const QUIET: Duration = Duration::from_millis(500);
/// The question that asks a file's diagnostics.
const DIAGNOSTIC: &str = "textDocument/diagnostic";
/// The token of the work a server does to answer a question of Forge's.
const OWN_WORK: &str = "forge";

/// `text` with LSP `edits` applied (positions in UTF-16 code units, as the client negotiates); `None` when an edit
/// falls outside it.
fn edited(text: &str, edits: &[Value]) -> Option<String> {
    let offset = |p: &Value| Some(Pos::from_json(p)?.index(text));
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| Some((offset(&e["range"]["start"])?, offset(&e["range"]["end"])?, e["newText"].as_str()?)))
        .collect::<Option<_>>()?;
    // applied from the last, so the earlier offsets hold
    spans.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = text.to_owned();
    for (from, to, new) in spans {
        if from > to || to > out.len() {
            return None;
        }
        out.replace_range(from..to, new);
    }
    Some(out)
}

/// A text's hash: what tells a document shown again from one shown as it is.
fn hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl RunningServer for Lsp {
    fn describe(&self) -> String {
        let fallback = self.name.split(' ').next().unwrap_or("");
        let name = self.info["serverInfo"]["name"].as_str().unwrap_or(fallback);
        let version = self.info["serverInfo"]["version"].as_str().unwrap_or("").split(' ').next().unwrap_or("");
        format!("{name} {version}").trim().to_owned()
    }

    fn alive(&self) -> bool {
        self.conn.alive()
    }

    fn stop(&mut self) {
        if self.conn.alive() {
            let _ = self.request("shutdown", Value::Null);
            self.conn.notify("exit", Value::Null);
        }
        self.conn.stop();
    }

    fn changed(&mut self, changes: &[FileChange]) {
        for file in changes.iter().map(|c| &c.path) {
            if self.is_open(file) && self.sync(file).is_err() {
                self.close(file);
            }
        }
        let event = |c: &FileChange| {
            let kind = match c.change {
                Change::Created => 1,
                Change::Edited => 2,
                Change::Deleted => 3,
            };
            json!({"uri": uri(&c.path), "type": kind})
        };
        let changes: Vec<Value> = changes.iter().map(event).collect();
        self.conn.notify("workspace/didChangeWatchedFiles", json!({"changes": changes}));
    }

    fn relay(&mut self) -> Option<&mut Lsp> {
        Some(self)
    }
}

/// A server without `type-service` code: it answers only the operations it serves (06.155).
impl TypeServer for Lsp {
    fn find(&mut self, _: &[Match]) -> Result<Findings, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn diagnose(&mut self, _: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn served(&mut self, asked: &Asked, gone: &AtomicBool) -> Result<Vec<ServedFile>, ServerError> {
        let (files, overlay) = absolute(&self.root.0, asked);
        self.served_files(asked.ask.unwrap_or(ServedAsk::WorkspaceDiagnostic), &files, &overlay, gone)
    }

    fn module_separator(&self) -> char {
        '.'
    }

    fn warm(&mut self, _: &Path) {}
}

/// An LSP diagnostic of the file shown as `path`.
pub fn diagnostic(path: &str, d: &Value) -> Diagnostic {
    let start = Pos::from_json(&d["range"]["start"]).unwrap_or_default();
    let code = match &d["code"] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    Diagnostic {
        path: path.to_owned(),
        line: start.line.saturating_add(1),
        column: start.character.saturating_add(1),
        severity: DiagSeverity::of_lsp(d["severity"].as_u64()),
        code,
        message: d["message"].as_str().unwrap_or_default().to_owned(),
    }
}

/// A served operation's files and overlay, absolute under `root`.
pub fn absolute(root: &Path, asked: &Asked) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let files = asked.files.iter().map(|f| root.join(f)).collect();
    (files, asked.overlay.iter().map(|o| (root.join(&o.path), o.text.clone())).collect())
}

/// What Forge reads of a document: the same for every server, which answers what it can of it.
fn capabilities() -> Value {
    json!({
        "definition": {"linkSupport": true},
        "diagnostic": {"tagSupport": {"valueSet": [2]}},
        "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
        "formatting": {},
        "hover": {"contentFormat": ["markdown", "plaintext"]},
        "inlayHint": {},
        "publishDiagnostics": {"versionSupport": true},
        "references": {},
        "synchronization": {"didSave": true},
        "typeDefinition": {"linkSupport": true},
        "typeHierarchy": {},
    })
}

/// The protocol's name of the language of `path`, a file of the repository at `root`; empty for one it does not read.
pub fn language_id<'s>(server: &'s ServerEntry, (root, path): (&Path, &Path)) -> &'s str {
    server.reads.language_id(&path.strip_prefix(root).unwrap_or(path).to_string_lossy()).unwrap_or_default()
}

/// A value as a list (`null`: none; one value: itself).
pub fn list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

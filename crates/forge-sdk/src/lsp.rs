//! The Language Server Protocol, for any server a tool file declares (06.155): started and initialized as its entry
//! says, its `workspace/configuration` answered from the entry's rendered `configuration`, documents shown to it in
//! memory, and every file's diagnostics asked. It knows the protocol, never a tool: a language's `type-service` code
//! builds its code questions on it, and a server without code answers only its served operations with it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::file_uri::{path_of, uri};
use forge_packs::model::support::ServedAsk;
use forge_packs::model::tool_serve::TypesServer;
use serde_json::{Value, json};

use crate::types::{
    Asked, DiagFile, FileDiagnostics, Findings, JsonRpc, LanguageClients, LanguageConnection, Listener, Match, Pending,
    ServedFile, ServerError, ServerLaunch, TypeServer,
};

/// A started language server, with the documents it was shown: their versions and the hashes of their texts.
pub struct Lsp {
    conn: Box<dyn LanguageConnection>,
    info: Value,
    name: String,
    server: TypesServer,
    /// The repository, and its URI (the workspace folder's).
    root: (PathBuf, String),
    versions: HashMap<String, (i64, u64)>,
}

impl Lsp {
    /// Starts and initializes the server `launch` resolved: initialized with its entry's `capabilities`, its
    /// `workspace/configuration` answered by section from the launch's settings.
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
                "textDocument": server.capabilities.clone().unwrap_or_else(|| json!({})),
                "workspace": {"configuration": true, "workspaceFolders": true},
            },
        });
        if launch.initialization.as_object().is_some_and(|o| !o.is_empty()) {
            params["initializationOptions"] = launch.initialization.clone();
        }
        let did_not_start = |e: ServerError| ServerError::Failed(format!("{name} did not start: {e}"));
        let conn = clients.start(launch, Box::new(wire)).map_err(did_not_start)?;
        let info = conn.request("initialize", params).wait().map_err(did_not_start)?;
        conn.notify("initialized", json!({}));
        let root = (launch.root.clone(), root);
        Ok(Lsp { conn, info, name, server: server.clone(), root, versions: HashMap::new() })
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

    /// Its name and version (`ty 0.0.86`).
    pub fn describe(&self) -> String {
        let fallback = self.name.split(' ').next().unwrap_or("");
        let name = self.info["serverInfo"]["name"].as_str().unwrap_or(fallback);
        let version = self.info["serverInfo"]["version"].as_str().unwrap_or("").split(' ').next().unwrap_or("");
        format!("{name} {version}").trim().to_owned()
    }

    /// Whether it still runs.
    pub fn alive(&self) -> bool {
        self.conn.alive()
    }

    /// Stops it.
    pub fn stop(&mut self) {
        if self.conn.alive() {
            let _ = self.request("shutdown", Value::Null);
            self.conn.notify("exit", Value::Null);
        }
        self.conn.stop();
    }

    /// Makes it see `text` as the content of `file`, in memory only.
    pub fn show(&mut self, file: &Path, text: &str) {
        let u = uri(file);
        let v = self.versions.get(&u).map_or(0, |(v, _)| *v) + 1;
        self.versions.insert(u.clone(), (v, hash(text)));
        if v == 1 {
            let language = language_id(&self.server, file);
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

    /// Makes it see `file` as it is on disk: shown when it was not, or was shown another text; left as it is
    /// otherwise.
    pub fn sync(&mut self, file: &Path) -> Result<(), ServerError> {
        let bytes = std::fs::read(file).map_err(|e| ServerError::Failed(format!("{}: {e}", file.display())))?;
        let text = String::from_utf8_lossy(&bytes);
        if self.versions.get(&uri(file)).is_none_or(|(_, h)| *h != hash(&text)) {
            self.show(file, &text);
        }
        Ok(())
    }

    /// Whether `file` was shown.
    pub fn is_open(&self, file: &Path) -> bool {
        self.versions.contains_key(&uri(file))
    }

    /// A file it was not shown changed on disk, or went.
    pub fn changed_on_disk(&self, file: &Path) {
        let kind = if file.exists() { 2 } else { 3 };
        self.conn.notify("workspace/didChangeWatchedFiles", json!({"changes": [{"uri": uri(file), "type": kind}]}));
    }

    /// The diagnostics `ask` gives (06.155): every file's (`workspace/diagnostic`), or `files`' (absolute) one by
    /// one (`textDocument/diagnostic`); each of `overlay`'s files (absolute) read as its text, then as it was again after (06.156). A file asked one
    /// by one is a document, so it is shown as on disk and stays shown, as in an editor: the next ask re-sends only
    /// the files whose text changed.
    pub fn diagnostics(
        &mut self,
        ask: ServedAsk,
        files: &[PathBuf],
        overlay: &[(PathBuf, String)],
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
        let answer = synced.and_then(|()| match ask {
            ServedAsk::WorkspaceDiagnostic => self.workspace(),
            ServedAsk::DocumentDiagnostic => self.asked(files),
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
        let answer = self.request("workspace/diagnostic", json!({"previousResultIds": held})).wait()?;
        Ok(list(&answer["items"])
            .iter()
            .filter_map(|item| {
                let path = path_of(item["uri"].as_str()?);
                Some(ServedFile { path, items: list(&item["items"]).to_vec(), formatted: None })
            })
            .collect())
    }

    /// Each file's diagnostics, asked of it (`textDocument/diagnostic`), the requests sent at once.
    fn asked(&self, files: &[PathBuf]) -> Result<Vec<ServedFile>, ServerError> {
        let pending: Vec<_> = files
            .iter()
            .map(|f| (f, self.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(f)}}))))
            .collect();
        pending
            .into_iter()
            .map(|(f, p)| Ok(ServedFile { path: f.clone(), items: list(&p.wait()?["items"]), formatted: None }))
            .collect()
    }

    /// Each file's text as the server formats it (`textDocument/formatting`), the requests sent at once: its edits
    /// applied to the text it was shown (`overlay`'s, else the disk's); given only where the text changes.
    fn formatted(&self, files: &[PathBuf], overlay: &[(PathBuf, String)]) -> Result<Vec<ServedFile>, ServerError> {
        let options = json!({"tabSize": 4, "insertSpaces": true});
        let pending: Vec<_> = files
            .iter()
            .map(|f| {
                (
                    f,
                    self.request(
                        "textDocument/formatting",
                        json!({"textDocument": {"uri": uri(f)}, "options": options}),
                    ),
                )
            })
            .collect();
        pending
            .into_iter()
            .map(|(f, p)| {
                let edits = list(&p.wait()?);
                let text = match overlay.iter().find(|(o, _)| o == f) {
                    Some((_, t)) => t.clone(),
                    None => {
                        std::fs::read_to_string(f).map_err(|e| ServerError::Failed(format!("{}: {e}", f.display())))?
                    }
                };
                let formatted = edited(&text, &edits).filter(|t| *t != text);
                Ok(ServedFile { path: f.clone(), items: Vec::new(), formatted })
            })
            .collect()
    }
}

/// `text` with LSP `edits` applied (positions in UTF-16 code units, as the client negotiates); `None` when an edit
/// falls outside it.
fn edited(text: &str, edits: &[Value]) -> Option<String> {
    // the byte offset of each line's start, then of a position within its line
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let offset = |p: &Value| -> Option<usize> {
        let line = usize::try_from(p["line"].as_u64()?).ok()?;
        let Some(&start) = starts.get(line) else {
            // a position past the last line is the text's end
            return Some(text.len());
        };
        let end = starts.get(line + 1).map_or(text.len(), |n| n - 1);
        let mut units = usize::try_from(p["character"].as_u64()?).ok()?;
        let mut at = start;
        for c in text[start..end].chars() {
            if units == 0 {
                break;
            }
            units = units.saturating_sub(c.len_utf16());
            at += c.len_utf8();
        }
        Some(at)
    };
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

/// A server without `type-service` code: it answers only the operations it serves (06.155).
impl TypeServer for Lsp {
    fn describe(&self) -> String {
        Lsp::describe(self)
    }

    fn alive(&self) -> bool {
        Lsp::alive(self)
    }

    fn stop(&mut self) {
        Lsp::stop(self);
    }

    fn changed(&mut self, path: &Path) {
        match (self.is_open(path), path.exists()) {
            (true, true) => {
                let _ = self.sync(path);
            }
            (true, false) => self.close(path),
            (false, _) => self.changed_on_disk(path),
        }
    }

    fn find(&mut self, _: &[Match]) -> Result<Findings, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn diagnose(&mut self, _: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn served(&mut self, asked: &Asked) -> Result<Vec<ServedFile>, ServerError> {
        let (files, overlay) = absolute(&self.root.0, asked);
        self.diagnostics(asked.ask.unwrap_or(ServedAsk::WorkspaceDiagnostic), &files, &overlay)
    }

    fn module_separator(&self) -> char {
        '.'
    }

    fn warm(&mut self, _: &Path) {}

    fn relay(&mut self) -> Option<&mut Lsp> {
        Some(self)
    }
}

/// A served operation's files and overlay, absolute under `root`.
pub fn absolute(root: &Path, asked: &Asked) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let files = asked.files.iter().map(|f| root.join(f)).collect();
    (files, asked.overlay.iter().map(|o| (root.join(&o.path), o.text.clone())).collect())
}

/// The language id of `path` by its extension, from a server entry's `languages` (`*`: any other).
pub fn language_id(server: &TypesServer, path: &Path) -> String {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    server.languages.get(ext).or_else(|| server.languages.get("*")).cloned().unwrap_or_default()
}

/// A value as a list (`null`: none; one value: itself).
pub fn list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

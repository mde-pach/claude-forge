//! The Language Server Protocol, for any server a tool file declares (06.155): started and initialized as its entry
//! says, its `workspace/configuration` answered from the entry's rendered `configuration`, documents shown to it in
//! memory, and every file's diagnostics asked. It knows the protocol, never a tool: a language's `type-service` code
//! builds its code questions on it, and a server without code answers only its served operations with it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::file_uri::{path_of, uri};
use forge_packs::model::tool_serve::TypesServer;
use serde_json::{Value, json};

use crate::types::{
    DiagFile, FileDiagnostics, Findings, JsonRpc, LanguageClients, LanguageConnection, Match, Overlaid, Pending,
    ServedFile, ServerError, ServerLaunch, TypeServer,
};

/// A started language server, with the documents it was shown and their versions.
pub struct Lsp {
    conn: Box<dyn LanguageConnection>,
    info: Value,
    name: String,
    server: TypesServer,
    /// The repository, and its URI (the workspace folder's).
    root: (PathBuf, String),
    versions: HashMap<String, i64>,
}

impl Lsp {
    /// Starts and initializes the server `launch` resolved: initialized with its entry's `capabilities`, its
    /// `workspace/configuration` answered by section from the launch's settings.
    pub fn start(launch: &ServerLaunch, clients: &dyn LanguageClients) -> Result<Lsp, ServerError> {
        let server = &launch.server;
        let name = server.name.clone();
        let configuration = launch.settings.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone()));
        let wire = JsonRpc { configuration: configuration.collect(), root: launch.root.clone() };
        let root = uri(&launch.root);
        let params = json!({
            "processId": std::process::id(),
            "rootUri": root,
            "workspaceFolders": [wire.folder()],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "textDocument": server.capabilities.clone().unwrap_or_else(|| json!({})),
                "workspace": {"configuration": true, "workspaceFolders": true},
            },
        });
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
        let v = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), v);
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

    /// Whether `file` was shown.
    pub fn is_open(&self, file: &Path) -> bool {
        self.versions.contains_key(&uri(file))
    }

    /// A file it was not shown changed on disk, or went.
    pub fn changed_on_disk(&self, file: &Path) {
        let kind = if file.exists() { 2 } else { 3 };
        self.conn.notify("workspace/didChangeWatchedFiles", json!({"changes": [{"uri": uri(file), "type": kind}]}));
    }

    /// Every file's diagnostics (`workspace/diagnostic`), each of `overlay`'s files (absolute) read as its text, then
    /// as it was again after (06.155, 06.156).
    pub fn workspace_diagnostics(&mut self, overlay: &[(PathBuf, String)]) -> Result<Vec<ServedFile>, ServerError> {
        let shown: Vec<(&PathBuf, bool)> = overlay
            .iter()
            .map(|(file, text)| {
                let was_open = self.is_open(file);
                self.show(file, text);
                (file, was_open)
            })
            .collect();
        // A server may hold the request while nothing changed from the results the client says it has (LSP 3.17
        // long-polling); one result it cannot have given, for the workspace folder, is always a change to report.
        let held = [json!({"uri": self.root.1, "value": "forge"})];
        let answer = self.request("workspace/diagnostic", json!({"previousResultIds": held})).wait();
        for (file, was_open) in shown {
            match std::fs::read(file).ok().filter(|_| was_open) {
                Some(bytes) => self.show(file, &String::from_utf8_lossy(&bytes)),
                None => self.close(file),
            }
        }
        let answer = answer?;
        Ok(list(&answer["items"])
            .iter()
            .filter_map(|item| {
                Some(ServedFile { path: path_of(item["uri"].as_str()?), items: list(&item["items"]).to_vec() })
            })
            .collect())
    }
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
        self.changed_on_disk(path);
    }

    fn find(&mut self, _: &[Match]) -> Result<Findings, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn diagnose(&mut self, _: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        Err(ServerError::Failed(format!("{} answers no code questions", self.name)))
    }

    fn workspace_diagnostics(&mut self, overlay: &[Overlaid]) -> Result<Vec<ServedFile>, ServerError> {
        let overlay: Vec<(PathBuf, String)> =
            overlay.iter().map(|o| (self.root.0.join(&o.path), o.text.clone())).collect();
        Lsp::workspace_diagnostics(self, &overlay)
    }

    fn module_separator(&self) -> char {
        '.'
    }

    fn warm(&mut self, _: &Path) {}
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

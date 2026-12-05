//! The language-server client the type-service code (pack code, R83) drives its server through: started from the
//! SDK's [`ServerLaunch`], initialized as the server entry says (`protocol`, `capabilities`, `configuration`),
//! with the documents it was shown kept with their versions.
//!
//! This is the implementation behind the SDK's [`LanguageClients`] port (resolution 116): pack code holds it as a
//! [`LanguageConnection`], never as this type. [`Clients`] opens them.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use forge_core::world::proc::{Invocation, Proc};
use forge_sdk::types::{self as sdk, LanguageClients, LanguageConnection, ServerError, ServerLaunch};
use serde_json::{Map, Value, json};

use crate::child::Stderr;
use crate::policy::{Supervision, Waits};
use crate::rpc::{Connection, Handler, Pending, Protocol, RequestError, Start};

/// The placeholder of a `configuration` value that stands for the settings the code configured.
const SETTINGS: &str = "{settings}";

/// A `file://` URI of an absolute path (its real path when it exists), percent-encoded.
pub fn uri(path: &Path) -> String {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = String::from("file://");
    for b in real.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(char::from(b)),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A started language server.
pub struct LanguageClient {
    connection: Connection,
    info: Value,
    name: String,
    languages: Map<String, Value>,
    versions: HashMap<String, i64>,
    /// What a tsserver was shown, by file: its next change is the span that differs.
    shown: HashMap<String, String>,
    root: std::path::PathBuf,
}

impl std::fmt::Debug for LanguageClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageClient").field("name", &self.name).finish_non_exhaustive()
    }
}

/// What starting a client needs beyond the launch.
#[derive(Clone, Copy)]
pub struct ClientWorld<'a> {
    /// The process runner children start through.
    pub proc: &'a Proc,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

impl LanguageClient {
    /// Starts the server `launch` resolved, and initializes it when it speaks LSP.
    pub fn start(launch: &ServerLaunch, world: ClientWorld<'_>) -> Result<LanguageClient, ServerError> {
        let section = &launch.section;
        let name = section.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        let protocol: Protocol = section
            .get("protocol")
            .cloned()
            .and_then(|p| serde_json::from_value(p).ok())
            .ok_or_else(|| ServerError::Failed(format!("{name}: no protocol")))?;
        let (program, args) =
            launch.command.split_first().ok_or_else(|| ServerError::Failed(format!("{name} has no command")))?;
        let invocation = Invocation::new(program).args(args).cwd(&launch.root);
        let handler = (protocol == Protocol::Lsp).then(|| configuration_handler(section, &launch.settings));
        let connection = Connection::start(Start {
            proc: world.proc,
            invocation,
            stderr: Stderr::Log(launch.log.clone()),
            protocol,
            handler,
            supervision: world.supervision,
            waits: world.waits,
        })
        .map_err(|e| ServerError::Failed(format!("{name} did not start: {e}")))?;
        let languages = section.get("languages").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut client = LanguageClient {
            connection,
            info: Value::Null,
            name,
            languages,
            versions: HashMap::new(),
            shown: HashMap::new(),
            root: launch.root.clone(),
        };
        if protocol == Protocol::Lsp {
            client.initialize(launch)?;
        }
        Ok(client)
    }

    fn initialize(&mut self, launch: &ServerLaunch) -> Result<(), ServerError> {
        let root = uri(&launch.root);
        let capabilities = launch.section.get("capabilities").cloned().unwrap_or_else(|| json!({}));
        let params = json!({
            "processId": std::process::id(),
            "rootUri": root,
            "workspaceFolders": [{"uri": root, "name": "root"}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "textDocument": capabilities,
                "workspace": {"configuration": true, "workspaceFolders": true},
            },
        });
        self.info = self
            .connection
            .request("initialize", params)
            .wait()
            .map_err(|e| ServerError::Failed(format!("{} did not start: {e}", self.name)))?;
        self.connection.notify("initialized", json!({}));
        Ok(())
    }

    /// Its name and version as it says (`ty 0.0.86`); without them, its entry's name.
    pub fn describe(&self) -> String {
        let fallback = self.name.split(' ').next().unwrap_or("");
        let name = self.info["serverInfo"]["name"].as_str().unwrap_or(fallback);
        let version = self.info["serverInfo"]["version"].as_str().unwrap_or("").split(' ').next().unwrap_or("");
        format!("{name} {version}").trim().to_owned()
    }

    /// Its `initialize` answer (`null` for a protocol without one).
    pub fn info(&self) -> &Value {
        &self.info
    }

    /// The connection: requests and notifications in the server's protocol.
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Whether it still runs.
    pub fn alive(&self) -> bool {
        self.connection.alive()
    }

    /// Stops it.
    pub fn stop(&self) {
        self.connection.stop();
    }

    /// The language id of `path` by its extension, from the entry's `languages` (`*`: any other).
    pub fn language_id(&self, path: &Path) -> String {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        self.languages
            .get(ext)
            .or_else(|| self.languages.get("*"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    /// Makes the server see `text` as the content of `path`, in memory only (LSP `didOpen`, then `didChange`;
    /// tsserver `open`, then `updateOpen` with the span that differs).
    pub fn show(&mut self, path: &Path, text: &str) {
        let u = uri(path);
        let v = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), v);
        if self.connection.protocol() == Protocol::Tsserver {
            self.show_tsserver(path, &u, v, text);
        } else if v == 1 {
            let language = self.language_id(path);
            self.connection.notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": u, "languageId": language, "version": v, "text": text}}),
            );
        } else {
            self.connection.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": u, "version": v}, "contentChanges": [{"text": text}]}),
            );
        }
    }

    /// Whether `path` was shown.
    pub fn is_open(&self, path: &Path) -> bool {
        self.versions.contains_key(&uri(path))
    }

    fn show_tsserver(&mut self, path: &Path, u: &str, v: i64, text: &str) {
        let file = path.to_string_lossy();
        if v == 1 {
            let kind = self.language_id(path);
            self.connection.notify(
                "open",
                json!({"file": file, "fileContent": text, "scriptKindName": kind, "projectRootPath": self.root}),
            );
        } else {
            let old = self.shown.get(u).map_or("", String::as_str);
            let (o, t) = (old.as_bytes(), text.as_bytes());
            let mut a = 0;
            while a < o.len() && a < t.len() && o[a] == t[a] {
                a += 1;
            }
            while a > 0 && !(old.is_char_boundary(a) && text.is_char_boundary(a)) {
                a -= 1;
            }
            let mut b = 0;
            while b < o.len() - a && b < t.len() - a && o[o.len() - 1 - b] == t[t.len() - 1 - b] {
                b += 1;
            }
            while b > 0 && !(old.is_char_boundary(o.len() - b) && text.is_char_boundary(t.len() - b)) {
                b -= 1;
            }
            let at = |i: usize| {
                let (line, offset) = line_offset(old, i);
                json!({"line": line, "offset": offset})
            };
            let change = json!({"start": at(a), "end": at(o.len() - b), "newText": &text[a..t.len() - b]});
            self.connection
                .notify("updateOpen", json!({"changedFiles": [{"fileName": file, "textChanges": [change]}]}));
        }
        self.shown.insert(u.to_owned(), text.to_owned());
    }

    /// A file it was not shown changed on disk, or went (LSP `didChangeWatchedFiles`; a tsserver opens and
    /// closes it, which makes it read it again).
    pub fn changed_on_disk(&self, path: &Path) {
        if self.connection.protocol() == Protocol::Tsserver {
            if path.exists() {
                let file = path.to_string_lossy();
                self.connection.notify("open", json!({"file": file, "projectRootPath": self.root}));
                self.connection.notify("close", json!({"file": file}));
            }
            return;
        }
        let kind = if path.exists() { 2 } else { 3 };
        self.connection
            .notify("workspace/didChangeWatchedFiles", json!({"changes": [{"uri": uri(path), "type": kind}]}));
    }

    /// Its pull diagnostics of what it has for `path` (LSP `textDocument/diagnostic`).
    pub fn diagnostics(&self, path: &Path) -> Pending {
        self.connection.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(path)}}))
    }
}

/// tsserver's 1-based line and UTF-16 offset of byte `index` of `text`.
fn line_offset(text: &str, index: usize) -> (usize, usize) {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    let before = &text[..index];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let offset: usize = text[start..index].chars().map(char::len_utf16).sum();
    (line + 1, offset + 1)
}

fn sdk_error(e: RequestError) -> ServerError {
    ServerError::Failed(e.to_string())
}

fn pending(p: Pending) -> sdk::Pending {
    sdk::Pending::new(move || p.wait().map_err(sdk_error))
}

impl LanguageConnection for LanguageClient {
    fn describe(&self) -> String {
        LanguageClient::describe(self)
    }

    fn info(&self) -> Value {
        self.info.clone()
    }

    fn alive(&self) -> bool {
        LanguageClient::alive(self)
    }

    fn stop(&mut self) {
        LanguageClient::stop(self);
    }

    fn request(&self, method: &str, params: Value) -> sdk::Pending {
        pending(self.connection.request(method, params))
    }

    fn notify(&self, method: &str, params: Value) {
        self.connection.notify(method, params);
    }

    fn language_id(&self, path: &Path) -> String {
        LanguageClient::language_id(self, path)
    }

    fn show(&mut self, path: &Path, text: &str) {
        LanguageClient::show(self, path, text);
    }

    fn is_open(&self, path: &Path) -> bool {
        LanguageClient::is_open(self, path)
    }

    fn changed_on_disk(&self, path: &Path) {
        LanguageClient::changed_on_disk(self, path);
    }

    fn diagnostics(&self, path: &Path) -> sdk::Pending {
        pending(LanguageClient::diagnostics(self, path))
    }
}

/// The [`LanguageClients`] port over [`LanguageClient`]: what the type service hands its languages' code.
#[derive(Clone, Copy)]
pub struct Clients<'a>(pub ClientWorld<'a>);

impl LanguageClients for Clients<'_> {
    fn start(&self, launch: &ServerLaunch) -> Result<Box<dyn LanguageConnection>, ServerError> {
        Ok(Box::new(LanguageClient::start(launch, self.0)?))
    }
}

/// Answers `workspace/configuration` from the entry's `configuration` (its `{settings}` value replaced by the
/// configured settings); any other request of the server's gets `null` per item.
fn configuration_handler(section: &Value, settings: &Value) -> Handler {
    let answers: Arc<HashMap<String, Value>> = Arc::new(
        section
            .get("configuration")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), if v.as_str() == Some(SETTINGS) { settings.clone() } else { v.clone() }))
            .collect(),
    );
    Box::new(move |method, params| match params.get("items").and_then(Value::as_array) {
        Some(items) if method == "workspace/configuration" => Value::Array(
            items
                .iter()
                .map(|i| {
                    i.get("section")
                        .and_then(Value::as_str)
                        .and_then(|s| answers.get(s))
                        .cloned()
                        .unwrap_or(Value::Null)
                })
                .collect(),
        ),
        Some(items) => Value::Array(vec![Value::Null; items.len()]),
        None => Value::Null,
    })
}

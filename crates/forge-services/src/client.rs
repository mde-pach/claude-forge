//! The language-server client the type-service code (pack code, R83) drives its server through: started from the
//! SDK's [`ServerLaunch`], initialized as the server entry says (`protocol`, `capabilities`, `configuration`),
//! with the documents it was shown kept with their versions.
//!
//! This is the implementation behind the SDK port the README describes ("Needs from forge-sdk"): pack code holds
//! it as that port, never as this type.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use forge_core::world::proc::Invocation;
use forge_sdk::types::{ServerError, ServerLaunch};
use serde_json::{Map, Value, json};

use crate::child::{Spawner, Stderr};
use crate::policy::{Supervision, Waits};
use crate::rpc::{Connection, Handler, Pending, Protocol, Start};

/// The placeholder of a `configuration` value that stands for the settings the code configured.
const SETTINGS: &str = "{settings}";

/// A `file://` URI of an absolute path, percent-encoded.
pub fn uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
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
}

impl std::fmt::Debug for LanguageClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageClient").field("name", &self.name).finish_non_exhaustive()
    }
}

/// What starting a client needs beyond the launch.
#[derive(Clone, Copy)]
pub struct ClientWorld<'a> {
    /// The port children start through.
    pub spawner: &'a dyn Spawner,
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
            spawner: world.spawner,
            invocation,
            stderr: Stderr::Log(launch.log.clone()),
            protocol,
            handler,
            supervision: world.supervision,
            waits: world.waits,
        })
        .map_err(|e| ServerError::Failed(format!("{name} did not start: {e}")))?;
        let languages = section.get("languages").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut client = LanguageClient { connection, info: Value::Null, name, languages, versions: HashMap::new() };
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

    /// Makes the server see `text` as the content of `path`, in memory only (LSP `didOpen`, then `didChange`).
    pub fn show(&mut self, path: &Path, text: &str) {
        let u = uri(path);
        let v = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), v);
        if v == 1 {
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

    /// A file it was not shown changed on disk, or went (LSP `didChangeWatchedFiles`).
    pub fn changed_on_disk(&self, path: &Path) {
        let kind = if path.exists() { 2 } else { 3 };
        self.connection
            .notify("workspace/didChangeWatchedFiles", json!({"changes": [{"uri": uri(path), "type": kind}]}));
    }

    /// Its pull diagnostics of what it has for `path` (LSP `textDocument/diagnostic`).
    pub fn diagnostics(&self, path: &Path) -> Pending {
        self.connection.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(path)}}))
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

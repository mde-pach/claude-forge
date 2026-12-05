//! A types server that speaks LSP (`protocol: lsp`): started and initialized as its section
//! says (the client's capabilities, its `workspace/configuration` answers), and the documents it
//! is shown, each in memory with its version.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use forge_packs::types_engine::TypesServer as ServerDecl;
use serde_json::{Value, json};

use crate::log_stdio;
use crate::rpc::{Handler, Lsp, Pending, Rpc};
use crate::text::uri;

/// An LSP server and the documents it was shown.
pub struct LspServer {
    pub rpc: Rpc,
    versions: HashMap<String, i64>,
    decl: ServerDecl,
    /// Its `initialize` answer.
    pub info: Value,
}

impl LspServer {
    /// Runs `argv` in `root` and initializes it as `decl` says; `settings` answers a
    /// configuration section whose value is `"{settings}"`.
    pub fn start(
        root: &Path,
        decl: &ServerDecl,
        argv: &[String],
        settings: &Value,
        log: &Option<PathBuf>,
    ) -> Result<LspServer, String> {
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| format!("{} has no command", decl.name))?;
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(root);
        let answers: HashMap<String, Value> = decl
            .configuration
            .iter()
            .map(|(section, v)| {
                let v = if v.as_str() == Some("{settings}") {
                    settings.clone()
                } else {
                    v.clone()
                };
                (section.clone(), v)
            })
            .collect();
        let handler: Handler = Box::new(move |method, params| {
            let items = params.get("items").and_then(Value::as_array);
            match items {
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
            }
        });
        let rpc = Rpc::spawn(cmd, Arc::new(Lsp), log_stdio(log), Some(handler))?;
        let root_uri = uri(root);
        let info = rpc
            .request(
                "initialize",
                json!({
                    "processId": std::process::id(),
                    "rootUri": root_uri,
                    "workspaceFolders": [{"uri": root_uri, "name": "root"}],
                    "capabilities": {
                        "general": {"positionEncodings": ["utf-16"]},
                        "textDocument": decl.capabilities,
                        "workspace": {"configuration": true, "workspaceFolders": true},
                    },
                }),
            )
            .wait()
            .map_err(|e| format!("{} did not start: {e}", decl.name))?;
        rpc.notify("initialized", json!({}));
        Ok(LspServer {
            rpc,
            versions: HashMap::new(),
            decl: decl.clone(),
            info,
        })
    }

    /// Its name and version as it says (`ty 0.0.86`): the version's first word; without a name,
    /// its section's name's first word.
    pub fn name(&self) -> String {
        let fallback = self.decl.name.split(' ').next().unwrap_or("");
        let name = self.info["serverInfo"]["name"].as_str().unwrap_or(fallback);
        let version = self.info["serverInfo"]["version"]
            .as_str()
            .unwrap_or("")
            .split(' ')
            .next()
            .unwrap_or("");
        format!("{name} {version}").trim().to_owned()
    }

    /// Makes the server see `text` as the content of `path` (in memory only).
    pub fn show(&mut self, path: &Path, text: &str) {
        let u = uri(path);
        let v = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), v);
        if v == 1 {
            self.rpc.notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": u, "languageId": self.decl.language_id(path), "version": v, "text": text}}),
            );
        } else {
            self.rpc.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": u, "version": v}, "contentChanges": [{"text": text}]}),
            );
        }
    }

    /// Whether `path` was shown.
    pub fn is_open(&self, path: &Path) -> bool {
        self.versions.contains_key(&uri(path))
    }

    /// A file it was not shown changed on disk (or went).
    pub fn changed_unopened(&self, path: &Path) {
        let kind = if path.exists() { 2 } else { 3 };
        self.rpc.notify(
            "workspace/didChangeWatchedFiles",
            json!({"changes": [{"uri": uri(path), "type": kind}]}),
        );
    }

    /// Its diagnostics of what it has for `path` (a report: `items`).
    pub fn diagnostics(&self, path: &Path) -> Pending {
        self.rpc.request(
            "textDocument/diagnostic",
            json!({"textDocument": {"uri": uri(path)}}),
        )
    }
}

//! The LSP hub (spec 06, "The LSP hub"): one language server per repository and language, shared by every client
//! that speaks LSP to it (an MCP server's language support in each session).
//!
//! - [`HubConfig`] and [`prepare`]: what the hub runs, from the tool whose `serve.lsp.languages` names the
//!   language: a server of its `serve.types` (`server`), or its `run` words with `paths` filled.
//! - [`service`]: the hub itself (`forge serve lsp <language> --hub`).
//! - [`proxy`]: what a client runs (`forge serve lsp <language>`): a stdio proxy to the hub, starting it when no hub
//!   answers (06.133).

pub mod proxy;
pub mod service;

use std::path::PathBuf;

use forge_core::ids::{PathComponent, ToolId};
use forge_packs::model::support::Tool;
use serde_json::{Value, json};

use crate::error::ServiceError;
use crate::launch::{Package, Resolution, command_of, fill, fill_json, path_of, strings, text, unavailable};
use crate::server::Fingerprint;

/// What a language's hub runs.
#[derive(Debug, Clone, PartialEq)]
pub struct HubConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The language.
    pub language: PathComponent,
    /// How notes name it.
    pub label: String,
    /// The language server's command line, or why none can run.
    pub command: Result<Vec<String>, String>,
    /// Merged into the first client's `initializationOptions` (`init`, its paths filled).
    pub init_options: Option<Value>,
    /// What it runs with (06.121).
    pub fingerprint: Fingerprint,
}

/// The tool whose `serve.lsp` serves `language`.
pub fn tool_for<'t>(tools: impl IntoIterator<Item = &'t Tool>, language: &str) -> Option<&'t Tool> {
    tools.into_iter().find(|t| {
        t.serve
            .as_ref()
            .and_then(|s| s.get("lsp"))
            .is_some_and(|l| strings(l.get("languages")).iter().any(|x| x == language))
    })
}

/// Prepares the hub of `language`, served by `tool`.
pub fn prepare(
    root: PathBuf,
    tool: &Tool,
    language: &PathComponent,
    resolution: &mut Resolution<'_, '_>,
) -> Result<HubConfig, ServiceError> {
    let serve = tool.serve.as_ref().map(|s| s.value().clone()).unwrap_or(Value::Null);
    let lsp = serve.get("lsp").cloned().ok_or_else(|| ServiceError::Unknown(language.to_string()))?;
    let (command, init_options) = match lsp.get("server").and_then(Value::as_str) {
        Some(name) => (server_command(tool, &serve, name, resolution), None),
        None => run_command(&tool.id, &lsp, resolution),
    };
    let fingerprint = Fingerprint::of(&json!({
        "tool": tool.id.as_str(), "language": language.as_str(), "lsp": lsp,
        "command": command.as_ref().ok(), "unavailable": command.as_ref().err(), "init": init_options,
    }));
    Ok(HubConfig { root, language: language.clone(), label: tool.label.clone(), command, init_options, fingerprint })
}

/// A server of the tool's `serve.types`, named by `lsp.server`: its first available candidate and its `args`.
fn server_command(
    tool: &Tool,
    serve: &Value,
    name: &str,
    resolution: &mut Resolution<'_, '_>,
) -> Result<Vec<String>, String> {
    let types = serve.get("types").cloned().unwrap_or(Value::Null);
    let entry = types
        .get("servers")
        .and_then(Value::as_array)
        .and_then(|s| s.iter().find(|e| text(e, "name") == name))
        .ok_or_else(|| format!("{}: no type-service server {name}", tool.id))?;
    let runtimes: Vec<ToolId> = strings(types.get("runtimes")).iter().filter_map(|r| ToolId::parse(r).ok()).collect();
    let candidates = Resolution::candidates(&tool.id, entry.get("run"))?;
    let launchable = resolution
        .choose(&candidates, &Package::default(), &runtimes)
        .map_err(|no| unavailable(no, &text(entry, "missing"), None))?;
    Ok(command_of(&launchable, &strings(entry.get("args"))).0)
}

/// `run` words with each `{name}` of `paths` filled by its first available candidate; and `init`, filled too.
fn run_command(
    tool: &ToolId,
    lsp: &Value,
    resolution: &mut Resolution<'_, '_>,
) -> (Result<Vec<String>, String>, Option<Value>) {
    let mut values = Vec::new();
    let paths = lsp.get("paths").and_then(Value::as_object).cloned().unwrap_or_default();
    for (name, path) in &paths {
        let found = Resolution::candidates(tool, path.get("candidates")).and_then(|c| {
            resolution.choose(&c, &Package::default(), &[]).map_err(|no| unavailable(no, &text(path, "missing"), None))
        });
        match found {
            Ok(l) => values.push((name.clone(), path_of(&l))),
            Err(why) => return (Err(why), None),
        }
    }
    let command = strings(lsp.get("run")).iter().map(|w| fill(w, &values)).collect();
    let init = lsp.get("init").filter(|v| !v.is_null()).map(|v| fill_json(v, &values));
    (Ok(command), init)
}

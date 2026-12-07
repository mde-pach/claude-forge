//! The LSP hub (spec 06, "The LSP hub"): one language server per repository and language, shared by every client
//! that speaks LSP to it (an MCP server's language support in each session).
//!
//! - [`HubConfig`] and [`prepare`]: what the hub runs, from the tool whose `serve.lsp.languages` names the
//!   language: a server of its `serve.types` (`server`), or its `run` words with `paths` filled.
//! - [`service`]: the hub itself (`forge serve lsp <language> --hub`).
//! - [`proxy`]: what a client runs (`forge serve lsp <language>`): a stdio proxy to the hub, starting it when no hub
//!   answers (06.133).

mod docs;
pub mod proxy;
pub mod service;

use std::path::PathBuf;

use forge_core::ids::PathComponent;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_serve::LspServe;
use serde_json::{Value, json};

use crate::error::ServiceError;
use crate::launch::{Package, Resolution, command_of, fill, fill_json, path_of, unavailable};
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
    tools.into_iter().find(|t| lsp_of(t).is_some_and(|l| l.languages.iter().any(|x| x == language)))
}

fn lsp_of(tool: &Tool) -> Option<&LspServe> {
    tool.serve.as_ref()?.lsp.as_ref()
}

/// Prepares the hub of `language`, served by `tool`.
pub fn prepare(
    root: PathBuf,
    tool: &Tool,
    language: &PathComponent,
    resolution: &mut Resolution<'_, '_>,
) -> Result<HubConfig, ServiceError> {
    let lsp = lsp_of(tool).ok_or_else(|| ServiceError::Unknown(language.to_string()))?;
    let (command, init_options) = match &lsp.server {
        Some(name) => (server_command(tool, name, resolution), None),
        None => run_command(lsp, resolution),
    };
    let fingerprint = Fingerprint::of(&json!({
        "tool": tool.id.as_str(), "file": tool.provenance.hash.to_string(), "language": language.as_str(),
        "command": command.as_ref().ok(), "unavailable": command.as_ref().err(), "init": init_options,
    }));
    Ok(HubConfig { root, language: language.clone(), label: tool.label.clone(), command, init_options, fingerprint })
}

/// A server of the tool's `serve.types`, named by `lsp.server`: its first available candidate and its `args`.
fn server_command(tool: &Tool, name: &str, resolution: &mut Resolution<'_, '_>) -> Result<Vec<String>, String> {
    let types = tool.serve.as_ref().and_then(|s| s.types.as_ref());
    let (types, entry) = types
        .and_then(|t| Some((t, t.server(name)?)))
        .ok_or_else(|| format!("{}: no type-service server {name}", tool.id))?;
    let launchable = resolution
        .choose(&entry.run, &Package::default(), &types.runtimes)
        .map_err(|no| unavailable(no, &entry.missing, None))?;
    Ok(command_of(&launchable, &entry.args).0)
}

/// `run` words with each `{name}` of `paths` filled by its first available candidate; and `init`, filled too.
fn run_command(lsp: &LspServe, resolution: &mut Resolution<'_, '_>) -> (Result<Vec<String>, String>, Option<Value>) {
    let mut values = Vec::new();
    for (name, path) in &lsp.paths {
        match resolution.choose(&path.candidates, &Package::default(), &[]) {
            Ok(l) => values.push((name.clone(), path_of(&l))),
            Err(no) => return (Err(unavailable(no, &path.missing, None)), None),
        }
    }
    let command = lsp.run.iter().map(|w| fill(w, &values)).collect();
    let init = lsp.init.as_ref().filter(|v| !v.is_null()).map(|v| fill_json(v, &values));
    (Ok(command), init)
}

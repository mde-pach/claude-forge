//! `forge serve mcp <server>` (06.138–06.141): the MCP server a bundled tool's `serve.mcp` declares, for one
//! Claude Code session. Its settings are written in its home (06.139), then this process stays between Claude
//! Code and the server as a line pass-through; when the server exits during the session its supervisor starts
//! it again, the MCP handshake is replayed and the calls in flight are answered with an error (06.140). The server
//! stops with its session (Claude Code closing stdin).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_core::ids::{PathComponent, ToolId};
use forge_core::output::{Note, NoteKind};
use forge_core::template::fill;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_serve::McpServe;
use forge_tools::ToolSpecs;
use forge_tools::provision::PinSource;
use serde_json::{Value, json};

use crate::error::ServiceError;
use crate::launch::Resolution;
use crate::server::ServerName;

mod proxy;

pub use proxy::{McpWorld, run};

/// The placeholder of `start.args` that stands for `start.project`.
const PROJECT: &str = "{project}";
/// The placeholder of `start.project` and `index` for the repository.
const ROOT: &str = "root";
/// The placeholder of `home.settings.entry` for a language server's command.
const COMMAND: &str = "{command}";

/// What an MCP server runs with.
#[derive(Debug, Clone, PartialEq)]
pub struct McpConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// How notes name it (`serve.mcp.label`).
    pub label: String,
    /// Its command line: the pinned executable and `start.args`.
    pub command: Vec<String>,
    /// Its home directory and the variable naming it (`home.variable`).
    pub home: Option<(String, PathBuf)>,
    /// Its settings file and the text it gets (06.139).
    pub settings: Option<(PathBuf, Settings)>,
    /// What preparing it said for the person.
    pub notes: Vec<Note>,
}

/// The settings file's section Forge owns: the key, the entry template, and the keys a new file needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The key whose section Forge writes (`ls_specific_settings`).
    pub key: String,
    /// Each language's entry (`{command}` filled).
    pub entry: serde_json::Map<String, Value>,
    /// Keys a file the server did not write yet must have.
    pub required: serde_json::Map<String, Value>,
    /// The languages Forge provides, each with its command.
    pub servers: Vec<(String, Vec<String>)>,
}

/// The tool whose `serve.mcp.server` is `server`.
pub fn tool_for<'t>(tools: impl IntoIterator<Item = &'t Tool>, server: &str) -> Option<&'t Tool> {
    tools.into_iter().find(|t| mcp_of(t).is_some_and(|m| m.server == server))
}

/// A tool's `serve.mcp`.
pub fn mcp_of(tool: &Tool) -> Option<&McpServe> {
    tool.serve.as_ref()?.mcp.as_ref()
}

/// What preparing an MCP server needs.
pub struct McpInput<'a, 'w> {
    /// The repository, absolute.
    pub root: &'a Path,
    /// The tool whose `serve.mcp` it is.
    pub tool: &'a Tool,
    /// The ids of its languages that hold in the project (06.141), as activation decided.
    pub holding: &'a BTreeSet<String>,
    /// This Forge's executable: a Forge-provided language's command is `forge serve lsp <language>`.
    pub forge: &'a Path,
    /// Its home (`<cache>/servers/<tool>/home/`).
    pub home: PathBuf,
    /// Tools (under `allowed`, so its pin is installed first: 06.138).
    pub resolution: Resolution<'a, 'w>,
}

/// Prepares an MCP server.
pub fn prepare(input: McpInput<'_, '_>) -> Result<McpConfig, ServiceError> {
    let McpInput { root, tool, holding, forge, home, resolution } = input;
    let mcp = mcp_of(tool).ok_or_else(|| ServiceError::Unknown(tool.id.to_string()))?;
    let label = mcp.label.clone();
    let resolved = resolution
        .table
        .resolve(resolution.unit, &tool.id)
        .map_err(|u| ServiceError::Unavailable(format!("{label} could not be started: {u}")))?;
    let root_text = root.to_string_lossy().into_owned();
    let values = [(ROOT, root_text.as_str())];
    let project: Vec<String> = mcp.start.project.iter().map(|w| fill(w, &values)).collect();
    let mut command = resolved.argv.clone();
    for arg in &mcp.start.args {
        if arg == PROJECT {
            command.extend(project.iter().cloned());
        } else {
            command.push(fill(arg, &values));
        }
    }
    let mut notes = Vec::new();
    let settings = mcp.home.as_ref().and_then(|h| h.settings.as_ref()).map(|s| {
        let mut servers = Vec::new();
        for language in &mcp.languages {
            let id = language.id.clone();
            let Some(provided) = language.provider.forge() else { continue };
            if !holding.contains(&id) {
                continue;
            }
            let failed = provided.iter().find_map(|t| {
                let t = forge_core::ids::ToolId::parse(t).ok()?;
                resolution.table.resolve(resolution.unit, &t).err().map(|u| u.to_string())
            });
            match failed {
                None => servers.push((
                    id.clone(),
                    vec![forge.to_string_lossy().into_owned(), "serve".to_owned(), "lsp".to_owned(), id],
                )),
                Some(why) => notes.push(Note::new(
                    NoteKind::Machine,
                    format!("Forge's server for {id} is not available for {label} ({why}); {label} uses its own"),
                )),
            }
        }
        let entry = s.entry.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let required = s.required.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let settings = Settings { key: s.key.clone(), entry, required, servers };
        (home.join(&s.file), settings)
    });
    let home = mcp.home.as_ref().map(|h| (h.variable.clone(), home.clone()));
    Ok(McpConfig { root: root.to_path_buf(), label, command, home, settings, notes })
}

/// A server's `.mcp.json` entry (10.32): Forge's `serve mcp <server>` where Forge is installed, else the pinned
/// server run without Forge (`start.without_forge`, its `{tool}`, `{package}`, `{version}` the tool's pin and
/// `{runtime}` its installer's pinned runtime; `start.args` from the directory Claude Code started in), each word
/// quoted for `sh`. The one place the MCP launch command is written.
pub fn entry(tool: &ToolId, mcp: &McpServe, specs: &ToolSpecs) -> Result<Value, ServiceError> {
    let pin = specs.get(tool).and_then(|s| s.provision.as_ref());
    let (package, version) = match pin {
        Some(p) => match &p.source {
            PinSource::Package(pk) => (pk.name.clone(), p.version.to_string()),
            PinSource::Release(_) => (tool.to_string(), p.version.to_string()),
        },
        None => (tool.to_string(), String::new()),
    };
    let runtime = pin
        .and_then(|p| match &p.source {
            PinSource::Package(pk) => specs.installer(&pk.ecosystem),
            PinSource::Release(_) => None,
        })
        .and_then(|i| i.provision.as_ref()?.installs.as_ref()?.runtime.as_ref().map(|r| r.version.clone()))
        .unwrap_or_default();
    let vars = [("runtime", runtime.as_str()), ("package", &package), ("version", &version), ("tool", tool.as_str())];
    let mut words: Vec<String> = mcp.start.without_forge.iter().map(|w| fill(w, &vars)).collect();
    let from_cwd = &mcp.start.from_cwd[..];
    let args = mcp.start.args.iter().flat_map(|a| if a == PROJECT { from_cwd } else { std::slice::from_ref(a) });
    words.extend(args.cloned());
    let server = PathComponent::parse(&mcp.server).map_err(|e| ServiceError::Name(e.to_string()))?;
    let forge = [forge_core::PROGRAM.to_owned()].into_iter().chain(ServerName::Mcp { server }.serve_args());
    let forge = forge_core::shell::join(&forge.collect::<Vec<_>>());
    let command = format!(
        "command -v {program} >/dev/null 2>&1 && exec {forge}; exec {}",
        forge_core::shell::join(&words),
        program = forge_core::PROGRAM
    );
    Ok(json!({"command": "sh", "args": ["-c", command], "alwaysLoad": true}))
}

/// The settings file's new text: `existing` without the owned key's section, the required keys a new file lacks,
/// then the owned section, one entry per Forge-provided language (06.139). Values are written as JSON, which YAML
/// reads.
pub fn settings_text(settings: &Settings, existing: &str) -> String {
    let key_line = format!("{}:", settings.key);
    let mut out = without_section(existing, &key_line);
    let json = |v: &Value| serde_json::to_string(v).unwrap_or_else(|_| "null".to_owned());
    let missing = settings.required.iter().filter(|(k, _)| !out.lines().any(|l| l.starts_with(&format!("{k}:"))));
    let required: String = missing.map(|(k, v)| format!("{k}: {}\n", json(v))).collect();
    out.insert_str(0, &required);
    if settings.servers.is_empty() {
        out.push_str(&format!("{}: {{}}\n", settings.key));
        return out;
    }
    out.push_str(&key_line);
    out.push('\n');
    for (id, cmd) in &settings.servers {
        out.push_str(&format!("  {id}:\n"));
        for (k, v) in &settings.entry {
            let v = if v.as_str() == Some(COMMAND) { json!(cmd) } else { v.clone() };
            out.push_str(&format!("    {k}: {}\n", json(&v)));
        }
    }
    out
}

/// `existing`'s lines without the section `key_line` opens (its indented and blank lines).
fn without_section(existing: &str, key_line: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in existing.lines() {
        skipping = line.starts_with(key_line) || (skipping && (line.starts_with([' ', '\t']) || line.is_empty()));
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Writes the settings file (in the server's home under the cache root) when its text changes.
fn write_settings(path: &Path, settings: &Settings) -> Result<(), ServiceError> {
    let before = std::fs::read_to_string(path).unwrap_or_default();
    let text = settings_text(settings, &before);
    if before == text {
        return Ok(());
    }
    forge_core::fs::write_atomic(path, text.as_bytes(), forge_core::fs::Mode::Private)
        .map_err(|e| ServiceError::state(&e.path, e.source))
}

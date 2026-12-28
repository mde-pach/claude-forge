//! `forge serve mcp <server>` (06.138–06.141): the MCP server a bundled tool's `mcp` declares, for one
//! Claude Code session. Its settings are written in its home (06.139), then this process stays between Claude
//! Code and the server as a line pass-through; when the server exits during the session its supervisor starts
//! it again, the MCP handshake is replayed and the calls in flight are answered with an error (06.140). The server
//! stops with its session (Claude Code closing stdin).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::json_template::{Given, JsonTemplate};
use forge_core::output::{Note, NoteKind};
use forge_packs::Catalog;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_pin::PackageHole;
use forge_packs::model::tool_serve::{CommandHole, PerLanguage};
use forge_tools::provision::PinSource;
use forge_tools::serve::Places;
use serde_json::{Value, json};

use crate::error::ServiceError;

mod proxy;

pub use proxy::{McpWorld, run};

/// What an MCP server runs with.
#[derive(Debug, Clone, PartialEq)]
pub struct McpConfig {
    /// The repository, absolute.
    pub root: PathBuf,
    /// How notes name it (its `label`).
    pub label: String,
    /// Its command line: the pinned executable and its `args`.
    pub command: Vec<String>,
    /// Its home directory and the variable naming it (`home_variable`).
    pub home: Option<(String, PathBuf)>,
    /// Its settings file and the text it gets (06.139).
    pub settings: Option<(PathBuf, Settings)>,
    /// What preparing it said for the person.
    pub notes: Vec<Note>,
}

/// Keys of a settings file, in order.
pub type Keys = Vec<(String, Value)>;

/// What Forge writes in a server's settings file (06.139).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// Keys written when the file has none.
    pub default: Keys,
    /// Keys written each time, each with an entry for each language Forge has a server for.
    pub set: Vec<(String, Vec<(String, Keys)>)>,
}

/// The tool `forge serve mcp <server>` runs.
pub fn tool_for<'t>(tools: impl IntoIterator<Item = &'t Tool>, server: &str) -> Option<&'t Tool> {
    tools.into_iter().find(|t| t.mcp.is_some() && t.id.as_str() == server)
}

/// What preparing an MCP server needs.
pub struct McpInput<'a, 'w> {
    /// The repository, absolute.
    pub root: &'a Path,
    /// The tool whose `mcp` it is.
    pub tool: &'a Tool,
    /// The ids of its languages that hold in the project (06.141), as activation decided.
    pub holding: &'a BTreeSet<String>,
    /// This Forge's executable: a Forge-provided language's command is `forge serve lsp <language>`.
    pub forge: &'a Path,
    /// Its home (`<cache>/servers/<tool>/home/`).
    pub home: PathBuf,
    /// Its tools and packages (under `allowed`, so its pin is installed first: 06.138).
    pub places: Places<'a, 'w>,
}

/// Prepares an MCP server.
pub fn prepare(input: McpInput<'_, '_>) -> Result<McpConfig, ServiceError> {
    let McpInput { root, tool, holding, forge, home, places } = input;
    let mcp = tool.mcp.as_ref().ok_or_else(|| ServiceError::Unknown(tool.id.to_string()))?;
    let label = tool.label.clone();
    let resolved = places
        .table
        .resolve(places.unit, &tool.id)
        .map_err(|u| ServiceError::Unavailable(format!("{label} could not be started: {u}")))?;
    let command = resolved.argv.iter().chain(&mcp.args).cloned().collect();
    let mut notes = Vec::new();
    let settings = mcp.settings.as_ref().map(|s| {
        let mut servers: Vec<(&String, Vec<String>)> = Vec::new();
        for (id, language) in mcp.languages.iter().filter(|(id, _)| holding.contains(*id)) {
            let Some(server) = &language.server else { continue };
            // the project's own file of a server's tool has none (06.4)
            let serves = places.table.catalog().tool(server).and_then(|t| t.language_server.as_ref());
            let started = match serves {
                Some(serves) => places.server(server, serves).map(|_| ()).map_err(|why| why.to_string()),
                None => Err(format!("the project's {server} has no language server")),
            };
            match started {
                Ok(()) => servers.push((
                    id,
                    vec![forge.to_string_lossy().into_owned(), "serve".to_owned(), "lsp".to_owned(), id.clone()],
                )),
                Err(why) => notes.push(Note::new(
                    NoteKind::Machine,
                    format!("Forge's server for {id} is not available for {label} ({why}); {label} uses its own"),
                )),
            }
        }
        let filled = |entry: &PerLanguage, cmd: &[String]| {
            let fill = |t: &JsonTemplate<CommandHole>| t.fill(&|CommandHole::Command| Given::Value(json!(cmd)));
            entry.entry.iter().filter_map(|(k, t)| Some((k.clone(), fill(t)?))).collect()
        };
        let each = |entry: &PerLanguage| servers.iter().map(|(id, cmd)| ((*id).clone(), filled(entry, cmd))).collect();
        let settings = Settings {
            default: s.default.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            set: s.set.iter().map(|(k, entry)| (k.clone(), each(entry))).collect(),
        };
        (home.join(&s.file), settings)
    });
    let home = mcp.home_variable.clone().map(|variable| (variable, home));
    Ok(McpConfig { root: root.to_path_buf(), label, command, home, settings, notes })
}

/// A server's `.mcp.json` entry (10.32): Forge's `serve mcp <server>` where Forge is installed, else its pinned package
/// run as its ecosystem's installer runs one (`run_once`), with the same `args`: Claude Code starts both in the
/// repository. Each word is quoted for `sh`. Both get the tool's `env`; its home (`home_variable`) is a folder of this
/// machine and stays out of the shared file. The one place the MCP launch command is written.
pub fn entry(tool: &Tool, catalog: &Catalog) -> Value {
    // it has a pin, and a package's installer has `run_once` (checked at load)
    let once = tool.pin.as_ref().and_then(|pin| {
        // a download is run where it is installed, by its name
        let PinSource::Package(package) = &pin.source else { return Some(vec![pin.program.clone()]) };
        let installer = catalog.installer(&package.ecosystem)?.pin.as_ref()?.installer.as_ref()?;
        let word = |h: &PackageHole| h.value(&package.name, &pin.version, &pin.program).into();
        Some(installer.run_once.as_ref()?.iter().map(|w| w.fill(word)).collect::<Vec<String>>())
    });
    let args = tool.mcp.iter().flat_map(|mcp| &mcp.args);
    let words: Vec<String> = once.unwrap_or_default().into_iter().chain(args.cloned()).collect();
    let forge = forge_core::shell::join(&[forge_core::PROGRAM, "serve", "mcp", tool.id.as_str()]);
    let command = format!(
        "command -v {program} >/dev/null 2>&1 && exec {forge}; exec {}",
        forge_core::shell::join(&words),
        program = forge_core::PROGRAM
    );
    let mut entry = json!({"command": "sh", "args": ["-c", command], "alwaysLoad": true});
    if !tool.env.is_empty() {
        let set = tool.env.iter().filter_map(|(name, value)| Some((name, value.as_ref()?)));
        entry["env"] = json!(set.collect::<BTreeMap<_, _>>());
    }
    entry
}

/// The settings file's new text: `existing` with the `default` keys it lacks, then each key `set`, one entry for each
/// language Forge has a server for (06.139). Values are written as JSON, which YAML reads.
pub fn settings_text(settings: &Settings, existing: &str) -> String {
    let json = |v: &Value| serde_json::to_string(v).unwrap_or_else(|_| "null".to_owned());
    let mut out = existing.to_owned();
    for (key, _) in &settings.set {
        out = without_section(&out, &format!("{key}:"));
    }
    let missing = settings.default.iter().filter(|(k, _)| !out.lines().any(|l| l.starts_with(&format!("{k}:"))));
    let default: String = missing.map(|(k, v)| format!("{k}: {}\n", json(v))).collect();
    out.insert_str(0, &default);
    for (key, languages) in &settings.set {
        if languages.is_empty() {
            out.push_str(&format!("{key}: {{}}\n"));
            continue;
        }
        out.push_str(&format!("{key}:\n"));
        for (id, entry) in languages {
            out.push_str(&format!("  {id}:\n"));
            entry.iter().for_each(|(k, v)| out.push_str(&format!("    {k}: {}\n", json(v))));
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

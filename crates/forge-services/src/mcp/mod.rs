//! `forge serve mcp <server>` (06.138–06.141): the MCP server a bundled tool's `mcp` declares, for one
//! Claude Code session. Its files are written in its home (06.139), then this process stays between Claude
//! Code and the server as a line pass-through; when the server exits during the session its supervisor starts
//! it again, the MCP handshake is replayed and the calls in flight are answered with an error (06.140). The server
//! stops with its session (Claude Code closing stdin).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::output::{Note, NoteKind};
use forge_core::template::Template;
use forge_packs::Catalog;
use forge_packs::model::support::{EnvHole, Tool};
use forge_packs::model::tool_pin::PackageHole;
use forge_packs::model::tool_serve::McpFileHole;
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
    /// The variables it is started with, `None` taking one away (06.44).
    pub env: BTreeMap<String, Option<String>>,
    /// Its own folder on this machine.
    pub home: PathBuf,
    /// Its files there and the text each gets before a start (06.139).
    pub files: Vec<(PathBuf, String)>,
    /// What preparing it said for the person.
    pub notes: Vec<Note>,
}

/// A language of the project, as the files of an MCP server name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// The id the server gives it.
    pub id: String,
    /// The command of Forge's language server for it, where Forge has one that can run here.
    pub command: Option<Vec<String>>,
}

/// The text of one of a server's files, `template`: a line naming `{language}` once for each of `languages`, one naming
/// `{command}` for those that have one (06.139).
pub fn file_text(template: &Template<McpFileHole>, name: &str, languages: &[Language]) -> String {
    let ids: Vec<&str> = languages.iter().map(|l| l.id.as_str()).collect();
    template.fill_lines(languages, |hole, language| match hole {
        McpFileHole::Name => Some(json!(name).to_string().into()),
        McpFileHole::Languages => Some(json!(ids).to_string().into()),
        McpFileHole::Language => Some(language?.id.as_str().into()),
        McpFileHole::Command => Some(json!(language?.command.as_ref()?).to_string().into()),
    })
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
    let mut languages = Vec::new();
    for (id, language) in mcp.languages.iter().filter(|(id, _)| holding.contains(*id)) {
        let given = language.server.as_ref().map(|server| {
            // the project's own file of a server's tool has none (06.4)
            let serves = places.table.catalog().tool(server).and_then(|t| t.language_server.as_ref());
            match serves {
                Some(serves) => places.server(server, serves).map(|_| ()).map_err(|why| why.to_string()),
                None => Err(format!("the project's {server} has no language server")),
            }
        });
        if let Some(Err(why)) = &given {
            notes.push(Note::new(
                NoteKind::Machine,
                format!("Forge's server for {id} is not available for {label} ({why}); {label} uses its own"),
            ));
        }
        let command = || vec![forge.to_string_lossy().into_owned(), "serve".to_owned(), "lsp".to_owned(), id.clone()];
        languages.push(Language { id: id.clone(), command: matches!(given, Some(Ok(()))).then(command) });
    }
    let files = mcp.home_files().map(|(file, text)| (home.join(file), file_text(text, "", &languages))).collect();
    let env = places.table.variables(tool);
    Ok(McpConfig { root: root.to_path_buf(), label, command, env, home, files, notes })
}

/// A server's `.mcp.json` entry (10.32): Forge's `serve mcp <server>` where Forge is installed, else its pinned package
/// run as its ecosystem's installer runs one (`run_once`), with the same `args`: Claude Code starts both in the
/// repository. Each word is quoted for `sh`. Both get the tool's `env`, a `${NAME}` as it is written (Claude Code reads
/// it); a value naming `{home}` is a folder of this machine and stays out of the shared file. The one place the MCP
/// launch command is written.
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
    let shared = |value: &Template<EnvHole>| value.try_fill(|EnvHole::Home| Err(())).ok();
    let set = tool.env.iter().filter_map(|(name, value)| Some((name, shared(value.as_ref()?)?)));
    let set: BTreeMap<&String, String> = set.collect();
    if !set.is_empty() {
        entry["env"] = json!(set);
    }
    entry
}

/// Writes `text` at `path` (in the server's folder under the cache root) unless the file holds it already.
fn write_file(path: &Path, text: &str) -> Result<(), ServiceError> {
    if std::fs::read_to_string(path).is_ok_and(|now| now == text) {
        return Ok(());
    }
    forge_core::fs::write_atomic(path, text.as_bytes(), forge_core::fs::Mode::Private)
        .map_err(|e| ServiceError::state(&e.path, e.source))
}

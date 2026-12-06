//! `forge serve mcp <server>` (06.138–06.141): the MCP server a bundled tool's `serve.mcp` declares, for one
//! Claude Code session. Its settings are written in its home (06.139), then this process stays between Claude
//! Code and the server as a line pass-through; when the server exits during the session its [`Supervisor`] starts
//! it again, the MCP handshake is replayed and the calls in flight are answered with an error (06.140). The server
//! stops with its session (Claude Code closing stdin).

use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

use forge_core::output::{Note, NoteKind};
use forge_core::world::clock::Clock;
use forge_core::world::proc::{Invocation, Proc};
use forge_packs::model::support::Tool;
use forge_sdk::types::JsonRpc;
use serde_json::{Value, json};

use crate::child::{Child, Framing, Spawn, Stderr};
use crate::error::ServiceError;
use crate::launch::{Resolution, fill, strings, text};
use crate::lifecycle::{Event as Life, Runtime, State, Supervisor};
use crate::policy::{Supervision, Waits};

/// The id of a replayed `initialize`, whose answer Claude Code must not see.
const REPLAY_ID: &str = "forge-replay";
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
    tools.into_iter().find(|t| t.serve.as_ref().and_then(|s| s.get("mcp")).is_some_and(|m| text(m, "server") == server))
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
    let mcp = tool
        .serve
        .as_ref()
        .and_then(|s| s.get("mcp"))
        .cloned()
        .ok_or_else(|| ServiceError::Unknown(tool.id.to_string()))?;
    let label = text(&mcp, "label");
    let resolved = resolution
        .table
        .resolve(resolution.resolver, resolution.unit, &tool.id)
        .clone()
        .map_err(|u| ServiceError::Unavailable(format!("{label} could not be started: {u}")))?;
    let root_text = root.to_string_lossy().into_owned();
    let values = [(ROOT.to_owned(), root_text)];
    let start = mcp.get("start").cloned().unwrap_or(Value::Null);
    let project: Vec<String> = strings(start.get("project")).iter().map(|w| fill(w, &values)).collect();
    let mut command = resolved.argv.clone();
    for arg in strings(start.get("args")) {
        if arg == PROJECT {
            command.extend(project.iter().cloned());
        } else {
            command.push(fill(&arg, &values));
        }
    }
    let mut notes = Vec::new();
    let home_section = mcp.get("home");
    let settings = home_section.and_then(|h| h.get("settings")).map(|s| {
        let mut servers = Vec::new();
        for language in mcp.get("languages").and_then(Value::as_array).into_iter().flatten() {
            let id = text(language, "id");
            let Some(provided) = language.get("provider").and_then(|p| p.get("forge")) else { continue };
            if !holding.contains(&id) {
                continue;
            }
            let failed = strings(Some(provided)).iter().find_map(|t| {
                let t = forge_core::ids::ToolId::parse(t).ok()?;
                resolution.table.resolve(resolution.resolver, resolution.unit, &t).clone().err().map(|u| u.to_string())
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
        let object = |k: &str| s.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
        let settings = Settings { key: text(s, "key"), entry: object("entry"), required: object("required"), servers };
        (home.join(text(s, "file")), settings)
    });
    let home = home_section.map(|h| (text(h, "variable"), home.clone()));
    Ok(McpConfig { root: root.to_path_buf(), label, command, home, settings, notes })
}

/// The settings file's new text: `existing` without the owned key's section, the required keys a new file lacks,
/// then the owned section, one entry per Forge-provided language (06.139). Values are written as JSON, which YAML
/// reads.
pub fn settings_text(settings: &Settings, existing: &str) -> String {
    let key_line = format!("{}:", settings.key);
    let mut out = String::new();
    let mut skipping = false;
    for line in existing.lines() {
        if line.starts_with(&key_line) {
            skipping = true;
            continue;
        }
        if skipping && (line.starts_with(' ') || line.starts_with('\t') || line.is_empty()) {
            continue;
        }
        skipping = false;
        out.push_str(line);
        out.push('\n');
    }
    let json = |v: &Value| serde_json::to_string(v).unwrap_or_else(|_| "null".to_owned());
    let mut required = String::new();
    for (k, v) in &settings.required {
        if !out.lines().any(|l| l.starts_with(&format!("{k}:"))) {
            required.push_str(&format!("{k}: {}\n", json(v)));
        }
    }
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

/// Writes the settings file when its text changes.
fn write_settings(path: &Path, settings: &Settings) -> Result<(), ServiceError> {
    let before = std::fs::read_to_string(path).unwrap_or_default();
    let text = settings_text(settings, &before);
    if before == text {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| ServiceError::state(dir, e))?;
    }
    forge_core::fs::write_atomic(path, text.as_bytes()).map_err(|e| ServiceError::state(path, e.source))
}

/// What the MCP proxy needs from the World.
#[derive(Clone, Copy)]
pub struct McpWorld<'a> {
    /// The process runner children start through.
    pub proc: &'a Proc,
    /// The clock.
    pub clock: &'a Clock,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
    /// Where notes for the person go (the composition root records them).
    pub notes: &'a dyn Fn(Note),
}

enum Event {
    Client(String),
    ClientClosed,
    Server(u64, String),
    ServerClosed(u64),
}

/// The proxy performing its server's effects: the running server and its generation.
struct Proxy<'a, 'w> {
    config: &'a McpConfig,
    world: &'a McpWorld<'w>,
    tx: Sender<Event>,
    server: Option<Child>,
    generation: u64,
}

impl Runtime for Proxy<'_, '_> {
    /// Starts the server; it is ready when it first answers.
    fn spawn(&mut self) -> Option<Life> {
        let Some((program, args)) = self.config.command.split_first() else {
            return Some(Life::StartFailed(format!("{} has no command", self.config.label)));
        };
        let mut inv = Invocation::new(program).args(args).cwd(&self.config.root);
        if let Some((variable, dir)) = &self.config.home {
            let _ = std::fs::create_dir_all(dir);
            inv = inv.env(variable, dir);
        }
        let spawn = Spawn {
            proc: self.world.proc,
            invocation: &inv,
            stderr: Stderr::Inherit,
            writes: Framing::Line,
            reads: Framing::Line,
        };
        let generation = self.generation + 1;
        let (lines, closed) = (self.tx.clone(), self.tx.clone());
        let on_line = move |_: &crate::child::Input, line: String| lines.send(Event::Server(generation, line)).is_ok();
        let on_end = move || {
            let _ = closed.send(Event::ServerClosed(generation));
        };
        match Child::start(spawn, on_line, on_end) {
            Ok(child) => {
                self.server = Some(child);
                self.generation = generation;
                None
            }
            Err(e) => Some(Life::StartFailed(e.to_string())),
        }
    }

    fn stop(&mut self) {
        if let Some(s) = self.server.take() {
            s.end(self.world.supervision.stop_grace, self.world.waits.poll);
        }
    }

    fn note(&mut self, note: Note) {
        (self.world.notes)(note);
    }
}

fn send(w: &mut (impl Write + ?Sized), line: &str) {
    let _ = w.write_all(line.as_bytes()).and_then(|()| w.write_all(b"\n")).and_then(|()| w.flush());
}

/// Why the server is not running.
fn ended(config: &McpConfig, state: &State) -> ServiceError {
    match state {
        State::GaveUp { why } => ServiceError::GaveUp { label: config.label.clone(), why: why.clone() },
        State::Failed { why, .. } => ServiceError::Failed { label: config.label.clone(), why: why.clone() },
        other => ServiceError::Failed { label: config.label.clone(), why: other.to_string() },
    }
}

/// Runs the MCP server of `config` for this session: writes its settings, then passes lines through until Claude
/// Code closes stdin or the server gives up.
pub fn run(config: &McpConfig, world: McpWorld<'_>) -> Result<(), ServiceError> {
    for n in &config.notes {
        (world.notes)(n.clone());
    }
    if let Some((path, settings)) = &config.settings {
        write_settings(path, settings)?;
    }
    let (tx, rx) = channel::<Event>();
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if tx.send(Event::Client(line)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::ClientClosed);
        });
    }
    let mut out = std::io::stdout();
    let mut sup = Supervisor::new(config.label.clone());
    let mut proxy = Proxy { config, world: &world, tx, server: None, generation: 0 };
    let (clock, policy) = (world.clock, world.supervision);
    // An MCP server has no socket: its configuration is fingerprinted only to mark it ready.
    let fingerprint = crate::server::Fingerprint::of(&json!({"command": config.command}));
    let _ = sup.drive(Life::StartRequested, clock, policy, &mut proxy);
    if proxy.server.is_none() {
        return Err(ended(config, &sup.state));
    }
    let mut handshake: Option<String> = None;
    let mut initialized: Option<String> = None;
    let mut in_flight: Vec<Value> = Vec::new();
    while let Ok(ev) = rx.recv() {
        match ev {
            Event::Client(line) => {
                if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                    match msg.get("method").and_then(Value::as_str) {
                        Some("initialize") => handshake = Some(line.clone()),
                        Some("notifications/initialized") => initialized = Some(line.clone()),
                        _ => {}
                    }
                    if msg.get("method").is_some()
                        && let Some(id) = msg.get("id")
                    {
                        in_flight.push(id.clone());
                    }
                }
                if let Some(s) = &proxy.server {
                    s.input.send(&line);
                }
            }
            Event::ClientClosed => break,
            Event::Server(g, line) if g == proxy.generation => {
                let msg = serde_json::from_str::<Value>(&line).ok();
                let answered = msg.as_ref().filter(|m| m.get("method").is_none()).and_then(|m| m.get("id").cloned());
                let replayed = answered.as_ref().and_then(Value::as_str) == Some(REPLAY_ID);
                if answered.is_some() && matches!(sup.state, State::Starting) {
                    let _ = sup.drive(Life::ReadyCheckPassed(fingerprint.clone()), clock, policy, &mut proxy);
                }
                if replayed {
                    continue;
                }
                if let Some(id) = answered {
                    in_flight.retain(|i| *i != id);
                }
                send(&mut out, &line);
            }
            Event::ServerClosed(g) if g == proxy.generation => {
                if let Some(s) = proxy.server.take() {
                    s.exited();
                }
                for id in in_flight.drain(..) {
                    let why = format!("{} restarted; make the call again.", config.label);
                    send(&mut out, &JsonRpc::error(&id, &why).to_string());
                }
                let event = match sup.state {
                    State::Starting => Life::StartFailed("it exited while starting".to_owned()),
                    _ => Life::Exited("it exited during the session".to_owned()),
                };
                let _ = sup.drive(event, clock, policy, &mut proxy);
                let Some(server) = &proxy.server else {
                    return Err(ended(config, &sup.state));
                };
                if let Some(h) = handshake.as_deref().and_then(|h| serde_json::from_str::<Value>(h).ok()) {
                    let mut m = h;
                    m["id"] = json!(REPLAY_ID);
                    server.input.send(&m.to_string());
                }
                if let Some(i) = &initialized {
                    server.input.send(i);
                }
            }
            Event::Server(..) | Event::ServerClosed(_) => {}
        }
    }
    sup.step(Life::Stopped, clock.since_epoch(), policy);
    proxy.stop();
    Ok(())
}

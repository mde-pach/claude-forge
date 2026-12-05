//! `claude-forge mcp <server>` (§17.8): what the project's `.mcp.json` runs to start a pack's
//! MCP server (its adapter's `mcp`).
//!
//! It installs the pinned server when it is missing, writes the machine-dependent settings (its
//! home's settings file: the commands of the language servers Forge provides), and stays between
//! Claude Code and the server as a line pass-through. When the server exits during the session it
//! is started again and the MCP handshake replayed, so the session keeps its tools; the calls that
//! were in flight are answered with an error, to be made again. Each restart is a note.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use forge_core::{Note, NoteKind};
use forge_packs::mcp::{self, Server};
use serde_json::{Value, json};

/// Restarts allowed within [`RESTART_WINDOW`] before the launcher gives up.
const RESTARTS_MAX: usize = 5;
const RESTART_WINDOW: Duration = Duration::from_secs(300);
/// The id of a replayed `initialize`, whose answer Claude Code must not see.
const REPLAY_ID: &str = "forge-mcp-replay";

pub fn run(name: &str) -> ExitCode {
    let Some(server) = mcp::servers().iter().find(|s| s.mcp.server == name) else {
        let known: Vec<&str> = mcp::servers()
            .iter()
            .map(|s| s.mcp.server.as_str())
            .collect();
        eprintln!(
            "forge: unknown MCP server {name:?} (known: {})",
            known.join(", ")
        );
        return ExitCode::from(2);
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root = match forge_home::find_repo_root(&cwd) {
        Ok(Some(r)) => r.path().to_path_buf(),
        _ => cwd.clone(),
    };
    let home = match forge_home::Home::from_env() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("forge: {e}");
            return ExitCode::from(2);
        }
    };
    let state = forge_home::RepoId::for_root(&root)
        .ok()
        .map(|id| home.repo_state_dir(&id));
    let note = |text: String| {
        eprintln!("forge: {text}");
        if let Some(s) = &state {
            forge_hooks::state::record_notes(s, &[Note::new(NoteKind::Environment, text)]);
        }
    };
    let cmd = match command(server, &home, &root, &note) {
        Ok(c) => c,
        Err(e) => {
            note(e);
            return ExitCode::from(1);
        }
    };
    proxy(server, cmd, &note)
}

/// The server on the project, as the session runs it: the pinned install (installed when
/// missing), the local settings written, its home in Forge's cache, piped stdin and stdout.
pub fn command(
    server: &Server,
    home: &forge_home::Home,
    root: &Path,
    note: &dyn Fn(String),
) -> Result<Command, String> {
    let mut cmd = base_command(server, home, root, note)?;
    cmd.args(server.mcp.start_args(&root.to_string_lossy()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Ok(cmd)
}

/// The pinned server's executable in `root`, its home's settings written and its home named.
fn base_command(
    server: &Server,
    home: &forge_home::Home,
    root: &Path,
    note: &dyn Fn(String),
) -> Result<Command, String> {
    let label = &server.mcp.label;
    let bin =
        install(home, server.tool).map_err(|e| format!("{label} could not be installed: {e}"))?;
    write_config(server, home, root, note);
    let dir = server_home(server, home);
    let _ = std::fs::create_dir_all(&dir);
    let mut cmd = Command::new(&bin);
    cmd.current_dir(root);
    if let Some(h) = &server.mcp.home {
        cmd.env(&h.variable, &dir);
    }
    Ok(cmd)
}

/// The servers set up in the project at `root`: those whose languages file is there.
pub fn set_up(root: &Path) -> Vec<&'static Server> {
    mcp::servers()
        .iter()
        .filter(|s| {
            s.mcp
                .languages_file()
                .is_some_and(|f| root.join(f).is_file())
        })
        .collect()
}

/// `forge apply`: the server's index of the project (its `index` arguments), so a session's
/// first queries do not wait for the language servers to read every file. Returns how long it
/// took; None: the server has no index.
pub fn index(
    server: &Server,
    home: &forge_home::Home,
    root: &Path,
) -> Option<Result<Duration, String>> {
    if server.mcp.index.is_empty() {
        return None;
    }
    let run = || -> Result<Duration, String> {
        let mut cmd = base_command(server, home, root, &|_| {})?;
        let started = Instant::now();
        let out = cmd
            .args(server.mcp.index_args(&root.to_string_lossy()))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{} could not run: {e}", server.mcp.label))?;
        if out.status.success() {
            Ok(started.elapsed())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = err.lines().rev().take(4).collect();
            Err(tail.into_iter().rev().collect::<Vec<_>>().join("\n    "))
        }
    };
    Some(run())
}

/// `forge apply`: starts the server once and asks it (its `probe` tool) about one of the
/// project's files of each language, so a session never begins with a language server that
/// cannot start. Downloads what the server runs for a language on the way. `Err`: the languages
/// whose server failed, and why.
pub fn check(
    server: &Server,
    home: &forge_home::Home,
    root: &Path,
) -> Result<Vec<String>, Vec<String>> {
    let m = &server.mcp;
    let label = &m.label;
    let (Some(probe), Some(path_arg), Some(file)) = (&m.probe, m.path_arg(), m.languages_file())
    else {
        return Ok(Vec::new());
    };
    let listed = std::fs::read_to_string(root.join(file)).unwrap_or_default();
    let langs = m.listed(&listed);
    if langs.is_empty() {
        return Ok(Vec::new());
    }
    let files = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let notes = std::cell::RefCell::new(Vec::new());
    let mut cmd =
        command(server, home, root, &|n| notes.borrow_mut().push(n)).map_err(|e| vec![e])?;
    // the server's own errors, quoted when it does not start
    let logs = server_home(server, home).join("logs");
    let err_log = logs.join("forge-check.stderr");
    let _ = std::fs::create_dir_all(&logs);
    if let Ok(f) = std::fs::File::create(&err_log) {
        cmd.stderr(f);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| vec![format!("{label} could not start: {e}")])?;
    let mut stdin = child.stdin.take().expect("piped");
    let (tx, rx) = channel::<String>();
    let stdout = child.stdout.take().expect("piped");
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let mut call =
        |id: u64, method: &str, params: Value, wait: Duration| -> Result<Value, String> {
            let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
            if !send(&mut stdin, &msg.to_string()) {
                return Err(format!("{label} stopped"));
            }
            let until = Instant::now() + wait;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                let line = rx
                    .recv_timeout(left)
                    .map_err(|_| format!("no answer within {}s", wait.as_secs()))?;
                let Ok(m) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if m.get("id") == Some(&json!(id)) {
                    if method == "initialize" {
                        let done = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
                        send(&mut stdin, &done.to_string());
                    }
                    return match m.get("error") {
                        Some(e) => Err(e.to_string()),
                        None => Ok(m["result"].clone()),
                    };
                }
            }
        };
    let init = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "forge", "version": env!("CARGO_PKG_VERSION")}});
    let mut ok = Vec::new();
    let mut failed = Vec::new();
    match call(1, "initialize", init, Duration::from_secs(120)) {
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            let text = std::fs::read_to_string(&err_log).unwrap_or_default();
            let tail: Vec<&str> = text.lines().rev().take(6).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            failed.push(if tail.is_empty() {
                format!("{label} did not start: {e}")
            } else {
                format!(
                    "{label} did not start: {e}; it said:\n    {}",
                    tail.join("\n    ")
                )
            });
        }
        Ok(_) => {
            for (n, l) in langs.iter().enumerate() {
                let Some(file) = files.split('\0').find(|f| {
                    f.rsplit_once('.')
                        .is_some_and(|(_, ext)| l.exts.iter().any(|e| e == ext))
                }) else {
                    continue;
                };
                let args = json!({"name": probe, "arguments": {path_arg: file}});
                match call(n as u64 + 2, "tools/call", args, Duration::from_secs(600)) {
                    Ok(r) if r.get("isError").and_then(Value::as_bool) != Some(true) => {
                        ok.push(l.id.to_string());
                    }
                    Ok(r) => failed.push(format!(
                        "{}: {}",
                        l.id,
                        r["content"][0]["text"].as_str().unwrap_or("failed")
                    )),
                    Err(e) => failed.push(format!("{}: {e}", l.id)),
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    failed.extend(notes.into_inner());
    if failed.is_empty() {
        Ok(ok)
    } else {
        Err(failed)
    }
}

/// The server's executable, installed when missing; Err: why it could not be (a download that
/// failed), said in full.
pub fn installed(server: &Server, home: &forge_home::Home) -> Result<PathBuf, String> {
    install(home, server.tool)
}

/// The pinned tool's executable, installed when missing (downloads allowed unless turned off).
fn install(home: &forge_home::Home, tool: &str) -> Result<PathBuf, String> {
    let p = forge_tools::Provisioner::new(home.clone());
    if let Some(path) = p.resolve(tool) {
        return Ok(path);
    }
    if crate::provisioning::downloads_off() {
        return Err(format!(
            "{tool} is not installed and downloads are turned off ({})",
            crate::provisioning::ENV_NO_DOWNLOAD
        ));
    }
    crate::provisioning::use_forge_path();
    p.ensure(tool).map_err(|n| n.to_string())
}

/// The settings file in the server's home (its `home.settings`): for each language of the
/// project (those its languages file lists) whose server Forge provides, the command the server
/// starts it with, `claude-forge lsp <language>`: the shim to Forge's hub, so every session of
/// the repository shares one language server.
fn write_config(server: &Server, home: &forge_home::Home, root: &Path, note: &dyn Fn(String)) {
    let m = &server.mcp;
    let Some(settings) = m.home.as_ref().and_then(|h| h.settings.as_ref()) else {
        return;
    };
    let listed = m
        .languages_file()
        .and_then(|f| std::fs::read_to_string(root.join(f)).ok())
        .unwrap_or_default();
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "claude-forge".into());
    let mut servers: Vec<(&str, Vec<String>)> = Vec::new();
    for l in m.listed(&listed) {
        let Some(tools) = l.provider.forge() else {
            continue;
        };
        match tools.iter().try_for_each(|t| install(home, t).map(|_| ())) {
            Ok(()) => servers.push((&l.id, vec![exe.clone(), "lsp".into(), l.id.clone()])),
            Err(e) => note(format!(
                "Forge's server for {} could not be installed for {} ({e}); {} uses its own",
                l.id, m.label, m.label
            )),
        }
    }
    let home_dir = server_home(server, home);
    let path = home_dir.join(&settings.file);
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    let text = mcp::home_settings(settings, &before, &servers);
    if before != text {
        let _ = std::fs::create_dir_all(&home_dir);
        let tmp = home_dir.join(format!(".{}.{}", settings.file, std::process::id()));
        if std::fs::write(&tmp, &text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// The server's home: its settings, what it downloads, its logs.
fn server_home(server: &Server, home: &forge_home::Home) -> PathBuf {
    home.cache_root().join(server.tool).join("home")
}

/// `claude-forge lsp <language>`: the shim between a language-server client (Serena) and Forge's
/// hub for this repository and language, which it starts when none answers. With `hub`, this
/// process is the hub.
pub fn lsp(language: &str, hub: bool) -> ExitCode {
    let Some((_, lang)) = mcp::language(language) else {
        eprintln!("forge: unknown language server {language:?}");
        return ExitCode::from(2);
    };
    if lang.provider.forge().is_none() {
        eprintln!("forge: Forge does not provide the {language} server");
        return ExitCode::from(2);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root = match forge_home::find_repo_root(&cwd) {
        Ok(Some(r)) => r.path().to_path_buf(),
        _ => cwd,
    };
    let home = match forge_home::Home::from_env() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("forge: {e}");
            return ExitCode::from(2);
        }
    };
    let Ok(id) = forge_home::RepoId::for_root(&root) else {
        eprintln!("forge: {} is not readable", root.display());
        return ExitCode::from(2);
    };
    let state = home.repo_state_dir(&id);
    let socket = forge_engine::socket_addr(&state.join(format!("lsp-{language}.sock")));
    if hub {
        let (command, init_options) = match hub_command(&home, &root, language) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("forge: {e}");
                return ExitCode::from(1);
            }
        };
        let config = forge_engine::hub::HubConfig {
            root,
            socket,
            command,
            init_options,
            idle: HUB_IDLE,
            log: Some(state.join(format!("lsp-{language}.log"))),
            starting: Some(state.join(format!("lsp-{language}.starting"))),
        };
        return match forge_engine::hub::serve(config) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("forge: {e}");
                ExitCode::from(1)
            }
        };
    }
    let start = || -> std::io::Result<()> {
        // one starter at a time: the others wait for its hub to answer
        let lock = state.join(format!("lsp-{language}.starting"));
        let _ = std::fs::create_dir_all(&state);
        if std::fs::create_dir(&lock).is_err() {
            let fresh = std::fs::metadata(&lock)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(15));
            if fresh {
                return Ok(());
            }
            let _ = std::fs::remove_dir(&lock);
            let _ = std::fs::create_dir(&lock);
        }
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args(["lsp", language, "--hub"]).current_dir(&root);
        let r = forge_engine::spawn_detached(&mut cmd);
        let lock2 = lock.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(15));
            let _ = std::fs::remove_dir(lock2);
        });
        r
    };
    match forge_engine::hub::shim(&socket, start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("forge: {e}");
            ExitCode::from(1)
        }
    }
}

/// The server the hub runs for `language` in the repository at `root`, and the initialization
/// options it adds to the first client's: the built-in adapter whose `lsp` serves it, its
/// templates filled with the first candidate of each path that is there (the project's own
/// install where it has one, else Forge's pinned one).
fn hub_command(
    home: &forge_home::Home,
    root: &Path,
    language: &str,
) -> Result<(Vec<String>, Option<Value>), String> {
    let adapters = forge_packs::adapter::Adapters::builtin();
    let (adapter, lsp) = adapters
        .all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find_map(|a| {
            let l = a
                .lsp
                .clone()
                .filter(|l| l.languages.iter().any(|x| x == language))?;
            Some((a, l))
        })
        .ok_or_else(|| format!("Forge provides no server for {language}"))?;
    // the adapter's types engine server: Forge's pinned tool, then its args
    if let Some(name) = &lsp.server {
        let server = adapter
            .types_engine
            .iter()
            .flat_map(|t| &t.servers)
            .find(|s| s.name == *name)
            .ok_or_else(|| format!("{}: no types engine server {name}", adapter.tool))?;
        let mut command = vec![install(home, &adapter.tool)?.to_string_lossy().into_owned()];
        command.extend(server.args.iter().cloned());
        return Ok((command, None));
    }
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    for (name, p) in &lsp.paths {
        paths.insert(name.clone(), hub_path(home, root, p)?);
    }
    let fill = |t: &str| -> String {
        forge_core::template::fill(
            t,
            &|n| paths.get(n).cloned(),
            forge_core::template::Unknown::Keep,
        )
    };
    fn fill_json(v: &Value, fill: &dyn Fn(&str) -> String) -> Value {
        match v {
            Value::String(s) => Value::String(fill(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| fill_json(x, fill)).collect()),
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), fill_json(x, fill)))
                    .collect(),
            ),
            x => x.clone(),
        }
    }
    let command = lsp.run.iter().map(|w| fill(w)).collect();
    let init = (!lsp.init.is_null()).then(|| fill_json(&lsp.init, &fill));
    Ok((command, init))
}

/// The first candidate of a hub path that is there; else the first error installing a pinned
/// tool, else its `missing`.
fn hub_path(
    home: &forge_home::Home,
    root: &Path,
    path: &forge_packs::mcp::LspPath,
) -> Result<String, String> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let mut error: Option<String> = None;
    for c in &path.candidates {
        if let Some(rel) = &c.project {
            let holds = c.version.as_ref().is_none_or(|v| {
                let installed =
                    forge_detect::deps::installed_version(root, &v.ecosystem, &v.package);
                v.holds(installed.and_then(|v| forge_packs::version::major(&v)))
            });
            if holds && let Some(p) = glob_file(root, rel) {
                return Ok(s(&p));
            }
        } else if let Some(tool) = &c.tool {
            match install(home, tool) {
                Ok(bin) => {
                    let Some(rel) = &c.file else {
                        return Ok(s(&bin));
                    };
                    // a pinned npm tool's install directory (`<dir>/bin/<binary>` is its command)
                    match bin.parent().and_then(Path::parent) {
                        Some(dir) => {
                            if let Some(p) = glob_file(dir, rel) {
                                return Ok(s(&p));
                            }
                        }
                        None => {
                            error.get_or_insert(format!("{tool}: no install directory"));
                        }
                    }
                }
                Err(e) => {
                    error.get_or_insert(e);
                }
            }
        } else if let Some(p) = c.program.as_deref().and_then(which) {
            return Ok(s(&p));
        }
    }
    Err(error
        .or_else(|| path.missing.clone())
        .unwrap_or_else(|| "a path of its command was not found".into()))
}

/// The file `rel` below `base`, a `*` segment any directory (the first that has the file).
fn glob_file(base: &Path, rel: &str) -> Option<PathBuf> {
    match rel.split_once("/*/") {
        None => Some(base.join(rel)).filter(|p| p.is_file()),
        Some((dir, rest)) => std::fs::read_dir(base.join(dir))
            .ok()?
            .flatten()
            .map(|e| e.path().join(rest))
            .find(|p| p.is_file()),
    }
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

/// How long a hub runs without a client before it stops its server and itself.
const HUB_IDLE: Duration = Duration::from_secs(600);

enum Event {
    /// A line from Claude Code.
    Client(String),
    /// Claude Code closed its end: the session is over.
    ClientClosed,
    /// A line from the server (generation, line).
    Server(u64, String),
    /// The server's output closed (generation).
    ServerClosed(u64),
}

struct Running {
    child: Child,
    stdin: ChildStdin,
    generation: u64,
}

fn spawn(cmd: &mut Command, generation: u64, tx: &Sender<Event>) -> std::io::Result<Running> {
    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let tx = tx.clone();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(Event::Server(generation, line)).is_err() {
                return;
            }
        }
        let _ = tx.send(Event::ServerClosed(generation));
    });
    Ok(Running {
        child,
        stdin,
        generation,
    })
}

fn send(stdin: &mut ChildStdin, line: &str) -> bool {
    stdin
        .write_all(line.as_bytes())
        .and_then(|()| stdin.write_all(b"\n"))
        .and_then(|()| stdin.flush())
        .is_ok()
}

fn to_client(out: &Arc<Mutex<std::io::Stdout>>, line: &str) {
    let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = o.write_all(line.as_bytes());
    let _ = o.write_all(b"\n");
    let _ = o.flush();
}

fn proxy(server: &Server, mut cmd: Command, note: &dyn Fn(String)) -> ExitCode {
    let label = &server.mcp.label;
    // the server's log on stderr reaches Claude Code's MCP log
    cmd.stderr(Stdio::inherit());
    let (tx, rx): (Sender<Event>, Receiver<Event>) = channel();
    let client_tx = tx.clone();
    thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if client_tx.send(Event::Client(line)).is_err() {
                return;
            }
        }
        let _ = client_tx.send(Event::ClientClosed);
    });
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let mut generation = 0;
    let mut server = match spawn(&mut cmd, generation, &tx) {
        Ok(s) => s,
        Err(e) => {
            note(format!("{label} could not start: {e}"));
            return ExitCode::from(1);
        }
    };
    let mut handshake: Option<String> = None;
    let mut initialized: Option<String> = None;
    let mut in_flight: Vec<Value> = Vec::new();
    let mut restarts: Vec<Instant> = Vec::new();
    while let Ok(ev) = rx.recv() {
        match ev {
            Event::Client(line) => {
                if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                    match msg.get("method").and_then(Value::as_str) {
                        Some("initialize") => handshake = Some(line.clone()),
                        Some("notifications/initialized") => initialized = Some(line.clone()),
                        _ => {}
                    }
                    if msg.get("method").is_some() {
                        if let Some(id) = msg.get("id") {
                            in_flight.push(id.clone());
                        }
                    }
                }
                send(&mut server.stdin, &line);
            }
            Event::ClientClosed => break,
            Event::Server(g, line) if g == server.generation => {
                let msg = serde_json::from_str::<Value>(&line).ok();
                let id = msg.as_ref().and_then(|m| {
                    m.get("method")
                        .is_none()
                        .then(|| m.get("id").cloned())
                        .flatten()
                });
                if id.as_ref().and_then(Value::as_str) == Some(REPLAY_ID) {
                    continue;
                }
                if let Some(id) = id {
                    in_flight.retain(|i| *i != id);
                }
                to_client(&out, &line);
            }
            Event::Server(..) => {}
            Event::ServerClosed(g) if g == server.generation => {
                let _ = server.child.wait();
                let now = Instant::now();
                restarts.retain(|t| now.duration_since(*t) < RESTART_WINDOW);
                if restarts.len() >= RESTARTS_MAX {
                    note(format!(
                        "{label} stopped {RESTARTS_MAX} times within {} minutes; it was not started again this session",
                        RESTART_WINDOW.as_secs() / 60
                    ));
                    return ExitCode::from(1);
                }
                restarts.push(now);
                for id in in_flight.drain(..) {
                    let err = json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": "The code tools restarted; make the call again."}});
                    to_client(&out, &err.to_string());
                }
                generation += 1;
                server = match spawn(&mut cmd, generation, &tx) {
                    Ok(s) => s,
                    Err(e) => {
                        note(format!("{label} could not be started again: {e}"));
                        return ExitCode::from(1);
                    }
                };
                note(format!(
                    "{label} stopped during a session and was started again"
                ));
                if let Some(h) = &handshake {
                    if let Ok(mut m) = serde_json::from_str::<Value>(h) {
                        m["id"] = json!(REPLAY_ID);
                        send(&mut server.stdin, &m.to_string());
                    }
                }
                if let Some(i) = &initialized {
                    send(&mut server.stdin, i);
                }
            }
            Event::ServerClosed(_) => {}
        }
    }
    drop(server.stdin);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if matches!(server.child.try_wait(), Ok(Some(_))) {
            return ExitCode::SUCCESS;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = server.child.kill();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hub's command is the adapter's `lsp`, its paths the first candidate there: the
    /// project's own native compiler for `typescript_tsgo`.
    #[test]
    fn the_hub_runs_the_adapters_lsp() {
        let d = tempfile::tempdir().unwrap();
        let tsc = d
            .path()
            .join("node_modules/@typescript/typescript-test/lib/tsc");
        std::fs::create_dir_all(tsc.parent().unwrap()).unwrap();
        std::fs::write(&tsc, "").unwrap();
        let home = forge_home::Home::new(d.path().join("cache"), d.path().join("state"));
        let (cmd, init) = hub_command(&home, d.path(), "typescript_tsgo").unwrap();
        assert_eq!(
            cmd,
            [
                tsc.to_string_lossy().into_owned(),
                "--lsp".into(),
                "--stdio".into()
            ]
        );
        assert_eq!(init, None);
        assert!(
            hub_command(&home, d.path(), "cobol")
                .unwrap_err()
                .contains("no server for cobol")
        );
        assert_eq!(
            glob_file(d.path(), "node_modules/@typescript/*/lib/tsc"),
            Some(tsc)
        );
    }
}

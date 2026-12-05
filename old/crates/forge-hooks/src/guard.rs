//! PreToolUse: the refusal of Forge's internal files, the Bash guard and snapshot, the test-edit
//! ask.

use std::path::{Path, PathBuf};

use forge_core::{Note, NoteKind};
use forge_guard::grammar::Call;
use forge_guard::parse::{self, Dir, Parsed, Start};
use forge_guard::{GuardCtx, Outcome};

use crate::agents::{self, Who};
use crate::input::HookInput;
use crate::review::{self, Ask};
use crate::rules::{self, HookCache};
use crate::snapshot::BashSnapshots;
use crate::{INTERNAL_REASON, Output, RUN_REASON, Runtime, pre_decision, testedit};
use forge_packs::mcp::{self, Kind};

pub fn pre_tool_use(rt: &Runtime, input: &HookInput, user: bool) -> Output {
    let cwd = rt.cwd(input);
    let tool = input.tool();
    // Forge's reviewer has every tool of the session: its commands go through the guard and the
    // internals refusal; it never edits, so the test-edit ask never applies, and its commands are
    // not snapshotted for the checks
    let mine = agents::who(input) == Who::Reviewer;
    let checks = !mine;
    // the project's rules, read once for this call
    let project = if user { None } else { rt.project(input) };
    let cache = std::cell::OnceCell::new();
    let rules = || {
        cache
            .get_or_init(|| project.as_ref().and_then(|p| p.rules(&rt.home)))
            .as_ref()
    };
    // at user level, the project's facts and commands' grammars (its hooks' cache)
    let project_cache: Option<HookCache> = match (user, tool) {
        (true, "Bash") => rt.project(input).and_then(|p| {
            std::fs::read(p.state.join("hook-cache.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
        }),
        _ => None,
    };
    let parsed = match (tool, input.command()) {
        ("Bash", Some(cmd)) => {
            // the repository's commands' grammars (§9.7): its own adapters' with the packs'
            let grammar = if user {
                project_cache.as_ref().map(HookCache::grammar)
            } else {
                rules().map(HookCache::grammar)
            };
            Some(parse::parse(
                cmd,
                &Start::new(Dir::Known(parse::normalize(&cwd)), rt.env.home_dir.clone())
                    .with_grammar(grammar.unwrap_or_else(forge_packs::cli::Commands::builtin)),
            ))
        }
        _ => None,
    };
    // the built-in refusals (Forge's internal files, a `claude-forge` command) are given once:
    // by the user level when it is set up, which runs in every directory, else by the project's
    let refusals_here = user || !rt.user_lock().is_some_and(|l| l.is_file());
    if refusals_here && names_internal(rt, input, &cwd, parsed.as_ref()) {
        return pre_decision("deny", INTERNAL_REASON);
    }
    if refusals_here && parsed.as_ref().is_some_and(|p| runs_forge(rt, p)) {
        let given = rt
            .project(input)
            .and_then(|p| crate::capabilities::given_line(rt, &p));
        let reason = match given {
            Some(g) => format!("{RUN_REASON} {g}"),
            None => RUN_REASON.to_string(),
        };
        return pre_decision("deny", &reason);
    }
    // the behaviour rules: a run of calls, a refusal given once (§6.2)
    if let Some(p) = &project
        && let Some(c) = rules()
        && let Some(out) = crate::behaviour::check(rt, p, c, input, parsed.as_ref(), &cwd)
    {
        return out;
    }
    // a permission target decided here, with its reason (`via: hook`)
    if let Some(out) = file_rule(rt, input, &cwd, user, rules) {
        return out;
    }
    if let Some((server, st)) = mcp::tool_of(tool) {
        return mcp_call(rt, input, &cwd, &server.mcp, st, user, mine, checks);
    }
    match (tool, parsed) {
        ("Bash", Some(parsed)) => {
            bash(rt, input, &cwd, &parsed, user, checks, rules, project_cache)
        }
        ("Edit" | "Write" | "MultiEdit", _) if !user && !mine => testedit::pre(rt, input, &cwd),
        _ => Output::silent(),
    }
}

/// A pack's MCP server's tool (§17.8), under the rules of the built-in tool it stands next to:
/// the refused ones refused; an edit of one file gets the test-edit ask; every edit, the working
/// tree snapshotted before it (`snapshot`), for the checks after it, as for a Bash command.
#[allow(clippy::too_many_arguments)]
fn mcp_call(
    rt: &Runtime,
    input: &HookInput,
    cwd: &Path,
    server: &mcp::Mcp,
    tool: &str,
    user: bool,
    mine: bool,
    snapshot: bool,
) -> Output {
    let kind = server.kind(tool);
    if kind == Kind::Refused {
        return pre_decision("deny", server.refusal(tool).unwrap_or_default());
    }
    match kind {
        Kind::Edit | Kind::MultiEdit => {}
        _ => return Output::silent(),
    }
    if user || mine {
        return Output::silent();
    }
    let answer = if kind == Kind::Edit {
        testedit::pre_mcp(rt, input, cwd, server, tool)
    } else {
        Output::silent()
    };
    if snapshot {
        if let Some(p) = rt.project(input) {
            bash_snapshot(rt, input, &p);
        }
    }
    answer
}

/// The guard on a Bash command, then (`snapshot`) the working tree before it runs, for the
/// checks after it. `project_cache`: at user level, the project's hooks' cache (its facts).
#[allow(clippy::too_many_arguments)]
fn bash<'c>(
    rt: &Runtime,
    input: &HookInput,
    cwd: &Path,
    parsed: &Parsed,
    user: bool,
    snapshot: bool,
    rules: impl Fn() -> Option<&'c HookCache>,
    project_cache: Option<HookCache>,
) -> Output {
    let command = input.command().unwrap_or("");
    let project = rt.project(input);
    let (cache, root) = if user {
        let Some(lock) = rt.user_lock() else {
            return Output::silent();
        };
        let cache = rules::load(
            &rt.user_state(),
            &rules::Source {
                lock,
                repo: None,
                packs_cache: Some(rt.home.packs_dir()),
            },
        );
        let root = project
            .as_ref()
            .map(|p| p.root.clone())
            .or_else(|| git_root(cwd))
            .unwrap_or_else(|| cwd.to_path_buf());
        (cache, root)
    } else {
        let Some(p) = project.as_ref() else {
            return Output::silent();
        };
        (rules().cloned(), p.root.clone())
    };
    // the project's facts (package managers) also serve the user-level rules
    let facts: Option<HookCache> = if user { project_cache } else { cache.clone() };
    let outcome = match cache.as_ref().and_then(HookCache::guard_set) {
        Some(set) => {
            let ctx = GuardCtx::new(&root, cwd)
                .with_home(rt.env.home_dir.clone())
                .with_facts(facts.map(|f| f.facts).unwrap_or_default())
                .with_grammar(parsed.grammar.clone())
                // what was uncommitted at the start of the turn: the person's work
                .with_turn(project.as_ref().and_then(|p| p.snapshot()));
            set.evaluate_parsed(parsed, command, &ctx)
        }
        None => Outcome::None,
    };
    let answer = match &outcome {
        Outcome::Deny(v) => return pre_decision("deny", &v.reason),
        Outcome::Ask(v) => {
            let ask = Ask {
                rule: &v.rule,
                concern: &v.reason,
                question: v.review.as_deref(),
                request: None,
            };
            let state = project
                .as_ref()
                .map_or_else(|| rt.user_state(), |p| p.state.clone());
            let session_dir = project.as_ref().map(|p| p.session_dir.clone());
            match review::review_ask(rt, input, &ask, &state, session_dir.as_deref(), cwd) {
                Some(out) => out,
                None => pre_decision("ask", &v.reason),
            }
        }
        Outcome::None => Output::silent(),
    };
    // a command that loads capabilities: each load is logged (§20.6)
    if !user
        && matches!(outcome, Outcome::None)
        && let Some(p) = &project
    {
        crate::capabilities::record_loads(rt, p, &forge_uses(rt, parsed));
    }
    if !user && snapshot {
        if let Some(p) = &project {
            bash_snapshot(rt, input, p);
        }
    }
    answer
}

/// The file tool a call stands for and the path it names, for the permission targets the hook
/// decides: the built-in file tools, and the MCP servers' reads and edits of one file (their path
/// relative to the project root).
pub(crate) fn file_call(input: &HookInput, cwd: &Path) -> Option<(&'static str, PathBuf)> {
    if let Some((server, tool)) = mcp::tool_of(input.tool()) {
        let as_tool = match server.mcp.kind(tool) {
            Kind::Read => "Read",
            Kind::Edit => "Edit",
            _ => return None,
        };
        let root = git_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
        let p = input.input_str(server.mcp.path_arg()?)?;
        return Some((as_tool, root.join(p)));
    }
    let (tool, key) = match input.tool() {
        "Read" => ("Read", "file_path"),
        "Edit" => ("Edit", "file_path"),
        "MultiEdit" => ("MultiEdit", "file_path"),
        "Write" => ("Write", "file_path"),
        "NotebookEdit" => ("NotebookEdit", "notebook_path"),
        "NotebookRead" => ("NotebookRead", "notebook_path"),
        _ => return None,
    };
    let p = Path::new(input.input_str(key)?);
    Some((
        tool,
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            cwd.join(p)
        },
    ))
}

/// A permission target the hook decides (`via: hook`) on a file tool: denied or asked with the
/// rule's reason, which the agent reads (a settings entry would refuse it without one). The
/// project's rules at project level, the user-level setup's at user level.
fn file_rule<'c>(
    rt: &Runtime,
    input: &HookInput,
    cwd: &Path,
    user: bool,
    rules: impl Fn() -> Option<&'c HookCache>,
) -> Option<Output> {
    let (tool, path) = file_call(input, cwd)?;
    let project = rt.project(input);
    let (cache, root) = if user {
        let lock = rt.user_lock()?;
        let cache = rules::load(
            &rt.user_state(),
            &rules::Source {
                lock,
                repo: None,
                packs_cache: Some(rt.home.packs_dir()),
            },
        )?;
        let root = project
            .as_ref()
            .map(|p| p.root.clone())
            .or_else(|| git_root(cwd))
            .unwrap_or_else(|| cwd.to_path_buf());
        (cache, root)
    } else {
        let p = project.as_ref()?;
        (rules()?.clone(), p.root.clone())
    };
    if cache.files.is_empty() {
        return None;
    }
    let home = rt.env.home_dir.as_deref();
    let path = path.to_string_lossy();
    let call = forge_packs::permission::Call { tool, path: &path };
    let hit = |decision: &str| {
        cache.files.iter().find(|f| {
            f.decision == decision
                && forge_packs::permission::FileRule::parse(&f.rule)
                    .is_some_and(|r| r.matches(call, &root, home))
        })
    };
    if let Some(f) = hit("deny") {
        return Some(pre_decision("deny", &f.reason));
    }
    let f = hit("ask")?;
    let ask = Ask {
        rule: &f.id,
        concern: &f.reason,
        question: f.review.as_deref(),
        request: None,
    };
    let state = project
        .as_ref()
        .map_or_else(|| rt.user_state(), |p| p.state.clone());
    let session_dir = project.as_ref().map(|p| p.session_dir.clone());
    Some(
        review::review_ask(rt, input, &ask, &state, session_dir.as_deref(), cwd)
            .unwrap_or_else(|| pre_decision("ask", &f.reason)),
    )
}

/// Snapshots the working tree before a Bash command, for the PostToolUse checks.
fn bash_snapshot(rt: &Runtime, input: &HookInput, p: &crate::Project) {
    let Some(key) = input.tool_key() else { return };
    let snaps = BashSnapshots::new(&p.root, &p.session_dir, &p.state);
    if !crate::state::ensure_dir(&snaps.dir) {
        return;
    }
    snaps.cleanup(None);
    let tree = snaps.tree(&key, true, rt.env.snapshot_cap);
    let text = match &tree {
        Some(t) => t.clone(),
        None => {
            p.note(&[Note::new(
                NoteKind::Environment,
                format!(
                    "The working tree could not be snapshotted within {}s, so the files Bash commands change are not checked after each command; the Stop check still covers them. Set FORGE_SNAPSHOT_TIMEOUT to allow more time.",
                    rt.env.snapshot_cap.as_secs()
                ),
            )]);
            "skipped".into()
        }
    };
    crate::state::write_atomic(&snaps.tree_file(&key), format!("{text}\n").as_bytes());
}

pub(crate) fn git_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// Forge's locks: committed files the agent may read, but never change (the version of Forge
/// that runs is the lock's).
const LOCKS: &[&str] = &["forge.lock", "forge-user.lock"];

/// Whether a Bash command runs Forge's command line: `claude-forge`, or a `forge` that is
/// Forge (not Foundry's). The agent never operates its harness; `forge test` (a project's local
/// rules' examples) and `claude-forge use` (a capability's text) stay open, as in the CLI.
fn runs_forge(rt: &Runtime, parsed: &Parsed) -> bool {
    parsed.commands.iter().any(|c| {
        c.starts.iter().any(|&i| {
            let forge = match c.name_at(i) {
                "claude-forge" => true,
                "forge" => is_forge(rt, &c.words[i].text),
                _ => false,
            };
            forge
                && c.words
                    .get(i + 1)
                    .is_none_or(|w| !OPEN_COMMANDS.contains(&w.text.as_str()))
        })
    })
}

/// Forge's commands the agent may run: `test` (a project's local rules' examples) and `use` (an
/// on-demand capability's text, §20.6).
const OPEN_COMMANDS: &[&str] = &["test", "use"];

/// The capability names a command line loads (`claude-forge use <name>`).
fn forge_uses(rt: &Runtime, parsed: &Parsed) -> Vec<String> {
    let mut out = Vec::new();
    for c in &parsed.commands {
        for &i in &c.starts {
            let forge = match c.name_at(i) {
                "claude-forge" => true,
                "forge" => is_forge(rt, &c.words[i].text),
                _ => false,
            };
            if forge
                && c.words.get(i + 1).is_some_and(|w| w.text == "use")
                && let Some(name) = c.words.get(i + 2)
            {
                out.push(name.text.clone());
            }
        }
    }
    out
}

/// Whether `forge` (a name or a path) is this binary: it resolves to a `claude-forge`, or to the
/// executable answering the hook.
fn is_forge(rt: &Runtime, word: &str) -> bool {
    let found = if word.contains('/') {
        Some(PathBuf::from(word))
    } else {
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|d| d.join(word))
                .find(|p| p.is_file())
        })
    };
    let Some(target) = found.and_then(|p| p.canonicalize().ok()) else {
        return false;
    };
    target.file_name().is_some_and(|n| n == "claude-forge")
        || rt.exe.canonicalize().is_ok_and(|e| e == target)
}

/// A word naming a path: its value after any `NAME=`, when it has a `/`, starts with `~` or is a
/// lock's name.
fn named(w: &str) -> Option<&str> {
    let w = w.rsplit_once('=').map_or(w, |(_, v)| v);
    (w.contains('/') || w.starts_with('~') || LOCKS.contains(&w)).then_some(w)
}

/// Whether word `wi` of `c` is an argument of a command that only reads it: its grammar (§9.7)
/// says the command or its subcommand `does: read`, and no `writes` option is given (`sed -i`).
fn only_read(parsed: &Parsed, c: &parse::SimpleCommand, wi: usize) -> bool {
    let Some(&s) = c.starts.iter().filter(|&&i| i < wi).max() else {
        return false;
    };
    let Some(call) = Call::at(&parsed.grammar, &c.words, s, &c.dir, None) else {
        return false;
    };
    if call.does() != Some(forge_packs::cli::Does::Read) {
        return false;
    }
    let writes = &call.options().writes;
    let args = forge_guard::args::Args::read(&c.words[call.at.min(c.words.len())..], |o| {
        call.options().takes_value(o)
    });
    !writes.iter().any(|w| args.has(w))
}

/// Whether the tool call names a file in Forge's cache or state, or changes one of its locks.
fn names_internal(rt: &Runtime, input: &HookInput, cwd: &Path, parsed: Option<&Parsed>) -> bool {
    let home = rt.env.home_dir.as_deref();
    let internal = |s: &str, base: &Path| -> bool {
        expand(s, base, home).is_some_and(|p| rt.home.is_internal_path(&p))
    };
    // the directory Forge puts on the agent's PATH is the agent's to read, never to change
    let on_path = |s: &str, base: &Path| -> bool {
        expand(s, base, home).is_some_and(|p| rt.home.is_in_path_dir(&p))
    };
    let reads = |s: &str, base: &Path| -> bool { internal(s, base) && !on_path(s, base) };
    let lock = |s: &str, base: &Path| -> bool {
        expand(s, base, home).is_some_and(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| LOCKS.contains(&n))
        })
    };
    // a call that changes the file it names
    let changes = |s: &str, base: &Path| internal(s, base) || lock(s, base);
    if let Some((server, tool)) = mcp::tool_of(input.tool()) {
        // an MCP server's paths are relative to the project root
        let root = git_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
        let reads_only = server.mcp.kind(tool) == Kind::Read;
        return server
            .mcp
            .paths
            .iter()
            .filter_map(|k| input.input_str(k))
            .any(|p| {
                if reads_only {
                    reads(p, &root)
                } else {
                    changes(p, &root)
                }
            });
    }
    match input.tool() {
        "Read" => input.input_str("file_path").is_some_and(|p| reads(p, cwd)),
        "Edit" | "Write" | "MultiEdit" => input
            .input_str("file_path")
            .is_some_and(|p| changes(p, cwd)),
        "NotebookRead" => input
            .input_str("notebook_path")
            .is_some_and(|p| reads(p, cwd)),
        "NotebookEdit" => input
            .input_str("notebook_path")
            .is_some_and(|p| changes(p, cwd)),
        "Grep" | "Glob" => {
            let base = input
                .input_str("path")
                .and_then(|p| expand(p, cwd, home))
                .unwrap_or_else(|| cwd.to_path_buf());
            (rt.home.is_internal_path(&base) && !rt.home.is_in_path_dir(&base))
                || input
                    .input_str("pattern")
                    .is_some_and(|p| (p.starts_with('/') || p.starts_with('~')) && reads(p, &base))
        }
        "Bash" => {
            let Some(cmd) = input.command() else {
                return false;
            };
            let roots = [rt.home.cache_root(), rt.home.state_root()];
            let mentions = cmd.contains("forge")
                || roots
                    .iter()
                    .any(|r| r.to_str().is_some_and(|r| cmd.contains(r)));
            if !mentions {
                return false;
            }
            let Some(parsed) = parsed else { return false };
            parsed.commands.iter().any(|c| {
                let base = c.dir.known().unwrap_or(cwd);
                let words = c.words.iter().enumerate().any(|(i, w)| {
                    named(&w.text).is_some_and(|w| {
                        (internal(w, base) && !(on_path(w, base) && only_read(parsed, c, i)))
                            || (lock(w, base) && !only_read(parsed, c, i))
                    })
                });
                let redirects = c.redirects.iter().any(|r| {
                    named(&r.target.text).is_some_and(|w| {
                        (internal(w, base) && (r.writes_file() || !on_path(w, base)))
                            || (lock(w, base) && r.writes_file())
                    })
                });
                words || redirects
            })
        }
        _ => false,
    }
}

/// `s` as an absolute path: `~` and `$HOME` expanded, relative to `base`.
fn expand(s: &str, base: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    for pre in ["~/", "$HOME/", "${HOME}/"] {
        if let Some(rest) = s.strip_prefix(pre) {
            return Some(home?.join(rest));
        }
    }
    if s == "~" || s == "$HOME" {
        return home.map(Path::to_path_buf);
    }
    if s.starts_with('$') || s.starts_with('~') {
        return None;
    }
    let p = Path::new(s);
    Some(if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    })
}

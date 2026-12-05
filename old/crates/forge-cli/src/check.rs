//! `forge check` (for CI, pre-commit and people) and `forge internal <builtin>` (what check
//! commands call).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Args;
use forge_check::builtins::{AdapterTools, BuiltinTools, Registry};
use forge_check::tools::ToolResolver;
use forge_check::{Checker, Mode, Options, checker::ActiveRule};
use forge_core::Note;
use serde::{Deserialize, Serialize};

use crate::provisioning;

#[derive(Args, Debug)]
#[command(group = clap::ArgGroup::new("mode").multiple(false))]
pub struct CheckArgs {
    /// What the next commit holds: the staged changes against HEAD, as staged (pre-commit).
    #[arg(long, group = "mode")]
    changed: bool,
    /// Everything since `git merge-base <REF> HEAD` (CI on a pull request).
    #[arg(long, value_name = "REF", group = "mode")]
    since: Option<String>,
    /// The whole project (CI on the default branch; the default).
    #[arg(long, group = "mode")]
    all: bool,
    /// The files changed during a turn, against its snapshot directory.
    #[arg(long, value_name = "DIR", group = "mode")]
    turn: Option<PathBuf>,
    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
    /// Check only these rules (comma-separated ids), whatever the detection says.
    #[arg(long, value_name = "IDS", hide = true)]
    rules: Option<String>,
}

#[derive(Args, Debug)]
pub struct InternalArgs {
    /// The builtin, without its `forge_` prefix.
    name: String,
    /// Its arguments.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

/// The builtins `forge internal` runs: the checker's machinery and the packs' extensions
/// (forge-extensions, §6.4), whose tools are `tools` through the checker's adapters and whose
/// registry answers are cached in Forge's cache.
pub fn default_registry(tools: Arc<dyn ToolResolver>) -> Registry {
    let mut r = Registry::new();
    let tools: Arc<dyn BuiltinTools> = Arc::new(AdapterTools::new(tools, forge_tools::lock_pins()));
    let home = forge_home::Home::from_env().ok();
    let opts = forge_extensions::Options {
        cache_dir: home.as_ref().map(|h| h.cache_root().join("infra")),
        registries: forge_extensions::Registries {
            cache_dir: home.as_ref().map(|h| h.cache_root().join("registry")),
            ..forge_extensions::Registries::default()
        },
        ..forge_extensions::Options::new(tools)
    };
    for b in forge_extensions::builtins(opts) {
        r.register_check(b);
    }
    r
}

pub fn internal(args: InternalArgs) -> ExitCode {
    let tools = provisioning::builtin_tools();
    let code = forge_check::builtins::internal_main(
        &default_registry(tools.clone()),
        &args.name,
        args.args,
        tools,
    );
    ExitCode::from(code.clamp(0, 255) as u8)
}

fn repo_root() -> Result<PathBuf, String> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err("not in a git repository".into());
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

/// What a repository's checker runs: the rules `forge apply` selects there (its packs, local
/// rules, forge.yaml), the file roles, the accepted changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Selected {
    pub rules: Vec<ActiveRule>,
    /// What the project's tool configs lack for the active rules (`forge apply`'s audits),
    /// for the whole project's audit to name; computed only when asked (`audits`).
    #[serde(default, skip)]
    pub unsatisfied: Vec<Note>,
    pub roles: BTreeMap<String, Vec<String>>,
    pub accept: Vec<forge_packs::model::Accept>,
    /// The rules files the active packs give now, for the hooks to tell a pack that became
    /// active since `forge apply` (§8.6).
    #[serde(default)]
    pub context: Vec<forge_hooks::PackContextNow>,
}

/// Plans the repository as `forge apply` does (`only`: these rule ids, whatever the detection).
pub fn select(root: &Path, only: Option<&str>) -> Result<Selected, String> {
    select_with(root, only, false)
}

/// [`select`]; with `audits`, what the tool configs lack for each active rule as notes.
fn select_with(root: &Path, only: Option<&str>, audits: bool) -> Result<Selected, String> {
    let cache = forge_home::Home::from_env().ok().map(|h| h.packs_dir());
    let set = forge_packs::load(
        Some(root),
        forge_packs::Options {
            cache_dir: cache.as_deref(),
        },
    )
    .map_err(|e| e.to_string())?;
    let config = forge_packs::load_project_config(root).map_err(|e| e.to_string())?;
    let selection = forge_check::select::project(root, &set, config.as_ref())?;
    let rules: Vec<ActiveRule> = match only {
        Some(ids) => {
            let want: Vec<&str> = ids.split(',').map(str::trim).collect();
            set.packs
                .values()
                .flat_map(|p| p.rules.iter())
                .chain(set.local_rules.iter())
                .filter(|r| want.contains(&r.id.as_str()))
                .cloned()
                .map(ActiveRule::new)
                .collect()
        }
        None => selection.rules,
    };
    let context = context_now(root, &set, &selection.plan);
    let unsatisfied = if audits {
        let probe = forge_check::probe::CheckerProbe::new(probe_tools(false));
        forge_render::report::audit_rules(&selection.plan, &probe)
            .into_iter()
            .filter(|a| a.status == forge_render::report::AuditStatus::Unsatisfied)
            .filter(|a| rules.iter().any(|r| r.rule.id == a.rule))
            .map(|a| {
                let dir = a.dir.map(|d| format!(" in {d}")).unwrap_or_default();
                Note::new(
                    forge_core::NoteKind::NotEnforced,
                    format!(
                        "not enforced: the {} config{dir} lacks {} (forge apply says what to add)",
                        a.tool, a.expects
                    ),
                )
                .for_rule(a.rule)
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(Selected {
        rules,
        unsatisfied,
        roles: selection.roles.map().clone(),
        accept: config.and_then(|c| c.accept).unwrap_or_default(),
        context,
    })
}

/// The rules files the plan's packs give, and what the repository's rules files (written at
/// apply, what the agent was given) hold that the packs active now no longer give: an item whose
/// `when` no longer holds, a pack no longer active.
fn context_now(
    root: &Path,
    set: &forge_packs::PackSet,
    plan: &forge_render::plan::Plan,
) -> Vec<forge_hooks::PackContextNow> {
    use forge_render::context::{rules_file_items, rules_file_path};
    let mut out = Vec::new();
    for (id, pack) in &set.packs {
        let path = rules_file_path(id);
        let now = plan.files.get(&path).map(|t| rules_file_items(t));
        let active = plan.packs.iter().any(|p| p.id == *id);
        let given = std::fs::read_to_string(root.join(&path)).ok();
        let given = given.as_deref().map(rules_file_items);
        let gone: Vec<String> = match given {
            Some(given) if active => pack
                .context
                .iter()
                .filter(|i| i.when.is_some() && given.contains(i.text.as_str()))
                .filter(|i| !now.is_some_and(|t| t.contains(i.text.as_str())))
                .map(|i| i.text.trim_end().to_string())
                .collect(),
            _ => Vec::new(),
        };
        let inactive = !active && given.is_some();
        if now.is_none() && gone.is_empty() && !inactive {
            continue;
        }
        out.push(forge_hooks::PackContextNow {
            path,
            pack: id.clone(),
            text: now.unwrap_or("").to_string(),
            gone,
            inactive,
        });
    }
    out
}

/// The cache of [`select`] for the hooks.
#[derive(Serialize, Deserialize)]
struct SelectionCache {
    key: String,
    selected: Selected,
}

/// What the selection depends on, as the hooks' rule cache keys it (Forge's build, the lock's
/// `rule_set`, the packaging files at the root), plus forge.yaml and the local packs and rules.
/// None when the repository has no lock (nothing applied): no cache then.
fn selection_key(home: &forge_home::Home, root: &Path, state: &Path) -> Option<String> {
    let source = forge_hooks::rules::Source {
        lock: root.join(forge_home::LOCK_FILE),
        repo: Some(root),
        packs_cache: Some(home.packs_dir()),
    };
    let hc = forge_hooks::rules::load(state, &source)?;
    let meta = |p: &Path| -> String {
        std::fs::metadata(p)
            .ok()
            .map(|m| {
                let t = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                format!("{}:{t}", m.len())
            })
            .unwrap_or_default()
    };
    Some(format!(
        "{}|{}|{}|{}|{}|{}",
        hc.build,
        hc.rule_set,
        hc.facts_key.unwrap_or_default(),
        meta(&root.join("forge.yaml")),
        meta(&root.join(".forge/packs")),
        meta(&root.join(".forge/rules")),
    ))
}

/// [`select`], from the state directory's cache when its key still holds: an edit's hook does
/// not plan the repository again.
pub fn select_cached(root: &Path) -> Result<Selected, String> {
    let Ok(home) = forge_home::Home::from_env() else {
        return select(root, None);
    };
    let Ok(id) = forge_home::RepoId::for_root(root) else {
        return select(root, None);
    };
    let state = home.repo_state_dir(&id);
    let Some(key) = selection_key(&home, root, &state) else {
        return select(root, None);
    };
    let file = state.join("checker-cache.json");
    if let Some(c) = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<SelectionCache>(&b).ok())
        .filter(|c| c.key == key)
    {
        return Ok(c.selected);
    }
    let selected = select(root, None)?;
    let cache = SelectionCache { key, selected };
    if let Ok(b) = serde_json::to_vec(&cache) {
        let tmp = file.with_extension(format!("tmp.{}", std::process::id()));
        if std::fs::create_dir_all(&state).is_ok() && std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
    Ok(cache.selected)
}

/// The checker of a selection. `download`: a missing pinned tool may be installed (`forge
/// check`, Stop; not after an edit). No types engine: see [`with_engine`].
pub fn checker_of(root: &Path, selected: Selected, download: bool) -> Checker {
    let mut c = Checker::new(root.to_path_buf(), selected.rules);
    c.roles = forge_check::scope::Roles::from_map(selected.roles);
    c.accept = selected.accept;
    c.tools = provisioning::tools(download);
    c
}

/// The checker for a repository, planned now (see [`select`]).
pub fn checker_with(root: &Path, only: Option<&str>, download: bool) -> Result<Checker, String> {
    Ok(checker_of(root, select(root, only)?, download))
}

/// The checker as `forge check` runs it (downloads allowed).
pub fn checker_for(root: &Path, only: Option<&str>) -> Result<Checker, String> {
    checker_with(root, only, true)
}

/// Gives the checker the types engine: started when none runs (`start`: `forge check`, Stop),
/// else only the daemon already running (after an edit). What could not be set up is notes.
pub fn with_engine(checker: &mut Checker, exe: &Path, start: bool) -> Vec<Note> {
    if start {
        let (oracle, notes) = forge_check::engine::start(
            &checker.root,
            &checker.rules,
            &checker.roles,
            checker.tools.as_ref(),
            !provisioning::downloads_off(),
            exe,
            env!("CARGO_PKG_VERSION"),
            None,
        );
        checker.types = oracle.map(|o| Arc::new(o) as Arc<dyn forge_check::astgrep::TypeOracle>);
        notes
    } else {
        checker.types = forge_check::engine::running(&checker.root)
            .map(|o| Arc::new(o) as Arc<dyn forge_check::astgrep::TypeOracle>);
        Vec::new()
    }
}

/// `forge engine serve --config <file>`: the types engine daemon (started detached), with the
/// configuration the checker wrote.
pub fn engine_serve(config: &Path) -> ExitCode {
    match forge_check::engine::serve(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("forge engine: {e}");
            ExitCode::from(2)
        }
    }
}

/// `forge engine start`: makes sure the engine of `root` runs for its typed rules and registers
/// `session` (detached, after SessionStart: it may download the pinned ty).
pub fn engine_start(root: &Path, session: &str, exe: &Path) -> Vec<Note> {
    let selected = match select_cached(root) {
        Ok(s) => s,
        Err(e) => {
            return vec![Note::new(
                forge_core::NoteKind::ForgeFailure,
                format!("The types engine was not started: the rules could not be loaded ({e})."),
            )];
        }
    };
    let tools = provisioning::tools(true);
    let (_, notes) = forge_check::engine::start(
        root,
        &selected.rules,
        &forge_check::scope::Roles::from_map(selected.roles),
        tools.as_ref(),
        !provisioning::downloads_off(),
        exe,
        env!("CARGO_PKG_VERSION"),
        Some(session),
    );
    notes
}

/// The tools as `forge status` and `forge apply` ask them.
pub fn probe_tools(download: bool) -> Arc<dyn ToolResolver> {
    provisioning::tools(download)
}

pub fn run(args: CheckArgs) -> ExitCode {
    let mode = if args.changed {
        Mode::Changed
    } else if let Some(r) = args.since.clone() {
        Mode::Since(r)
    } else if let Some(t) = args.turn.clone() {
        Mode::Turn(t)
    } else {
        Mode::All
    };
    let mode_all = mode == Mode::All;
    let result = repo_root().and_then(|root| {
        let selected = select_with(&root, args.rules.as_deref(), mode_all)?;
        let unsatisfied = selected.unsatisfied.clone();
        let mut checker = checker_of(&root, selected, true);
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let notes = with_engine(&mut checker, &exe, true);
        // the commit check reads what the commit holds: the unstaged edits aside meanwhile
        let (_signals, unstaged, opts) = if args.changed {
            let signals = crate::staged::hold_signals();
            (
                Some(signals),
                crate::staged::hide(&root)?,
                Options::commit(exe),
            )
        } else if mode == Mode::All {
            (None, None, Options::audit(exe))
        } else {
            (None, None, Options::stop(exe))
        };
        let checked = checker.check(mode, &opts).map_err(|e| e.to_string());
        let put_back = unstaged.map_or(Ok(()), crate::staged::Unstaged::restore);
        if forge_check::shell::interrupted() {
            // interrupted (Ctrl-C at the commit): the edits are back, nothing else is said
            if let Err(e) = put_back {
                eprintln!("{e}");
            }
            return Err("the check was interrupted".into());
        }
        let mut o = checked?;
        if let Err(e) = put_back {
            // never a commit while the person's edits are not where they were
            eprintln!("{e}");
            o.exit = o.exit.max(2);
        }
        o.report.notes.extend(notes);
        o.report.notes.extend(unsatisfied);
        Ok(o)
    });
    match result {
        Ok(o) => {
            let mut out = std::io::stdout().lock();
            if args.json {
                let _ = writeln!(out, "{}", forge_check::output::json(&o));
            } else if std::env::var_os("CLAUDECODE").is_some() {
                // run by Claude Code (its Bash tool, or a git hook it triggered): Claude reads only
                // what it can fix; the notes go to `forge status`
                if let (Ok(home), Ok(root)) = (forge_home::Home::from_env(), repo_root()) {
                    let state = home.repo_state_dir(&forge_home::RepoId::from_physical_path(&root));
                    forge_hooks::state::record_notes(&state, &o.report.notes);
                }
                let text = o.report.agent_text(40);
                if !text.is_empty() {
                    let _ = writeln!(out, "{text}");
                }
            } else {
                let text = if mode_all {
                    forge_check::output::audit_text(&o)
                } else {
                    forge_check::output::person_text(&o)
                };
                let _ = write!(out, "{text}");
                // a commit refused: how the person accepts what they mean to keep
                if args.changed && o.status == forge_check::checker::Status::Fail {
                    let config = repo_root()
                        .ok()
                        .and_then(|r| std::fs::read_to_string(r.join("forge.yaml")).ok());
                    let v = env!("CARGO_PKG_VERSION");
                    let version: String = v.split('.').take(2).collect::<Vec<_>>().join(".");
                    let _ = write!(
                        out,
                        "{}",
                        forge_check::output::accept_hint(&o, config.as_deref(), &version)
                    );
                }
            }
            ExitCode::from(o.exit as u8)
        }
        Err(e) => {
            eprintln!("forge check: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `forge_<name>` a pack's check command calls is a builtin `forge internal` runs:
    /// the checker's machinery or a domain crate's. A name nobody registered would only be a
    /// "not available yet" note, so the rule would never be enforced.
    #[test]
    fn every_builtin_the_packs_call_is_registered() {
        let registry = default_registry(Arc::new(forge_check::tools::LocalTools::default()));
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let re = regex::Regex::new(r"forge_[a-z_]+").unwrap();
        let mut used = std::collections::BTreeSet::new();
        let mut stack = vec![packs];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(text) = std::fs::read_to_string(&p) {
                    // an adapter's comments tell its history (the shell functions it replaced);
                    // its `run_by` names builtins
                    let text = if d.ends_with("adapters") {
                        text.lines()
                            .filter(|l| !l.trim_start().starts_with('#'))
                            .collect::<Vec<_>>()
                            .join("\n")
                    } else {
                        text
                    };
                    // a key of the data (`forge_config:`) is not a call
                    used.extend(
                        re.find_iter(&text)
                            .filter(|m| !text[m.end()..].starts_with(':'))
                            .map(|m| m.as_str().to_string()),
                    );
                }
            }
        }
        assert!(used.len() > 30, "{used:?}");
        let missing: Vec<&String> = used
            .iter()
            .filter(|n| !registry.has(n.trim_start_matches("forge_")))
            .collect();
        assert!(missing.is_empty(), "unregistered builtins: {missing:?}");
        // a check command reaches a builtin through the preamble's shell functions
        let names: Vec<&str> = forge_check::shell::builtin_names().collect();
        let undefined: Vec<&String> = used
            .iter()
            .filter(|n| !names.contains(&n.trim_start_matches("forge_")))
            .collect();
        assert!(undefined.is_empty(), "no shell function for: {undefined:?}");
        let dead: Vec<&&str> = names.iter().filter(|n| !registry.has(n)).collect();
        assert!(
            dead.is_empty(),
            "shell functions no builtin answers: {dead:?}"
        );
    }
}

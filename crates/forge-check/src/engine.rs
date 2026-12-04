//! The types engine as the checker's [`TypeOracle`]: forge-engine's daemon, asked over its socket.
//!
//! `forge check` and Stop start the daemon when none answers ([`start`]): its configuration is,
//! for each language the active rules need an engine for, its adapter's `types_engine` section
//! with what it runs resolved here (Forge's pinned tool, installed first when the run may
//! download; the project's package; a runtime), the project's environment, and what the pack's
//! types code configures (forge-ecosystems: ty's packages without typing). After an edit, only a
//! daemon already running is asked ([`running`]): starting one takes seconds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use forge_core::{Note, NoteKind};
use forge_engine::types::{Context, Environment, PackageLayout, ServerConfig};
use forge_engine::{Binding, Client, Condition, EngineConfig, Lang, Match};
use forge_packs::model::{Language, Rule, Stage, Target, WhereCondition};
use forge_packs::types_engine::Run;

use crate::astgrep::{AstMatch, Compiled, TypeOracle, target_of};
use crate::checker::ActiveRule;
use crate::scope::Roles;
use crate::tools::{ToolResolver, is_exe};

/// forge-engine's daemon, as the checker asks it.
pub struct EngineOracle {
    client: Client,
    /// After an edit: an engine still loading is silent (Stop asks again).
    edit: bool,
}

/// The engine's conditions of a rule's `where`.
fn conditions(rule: &Compiled) -> BTreeMap<String, Condition> {
    rule.target
        .where_
        .iter()
        .flatten()
        .filter_map(|(var, c)| {
            let c: Condition = serde_json::to_value(c)
                .ok()
                .and_then(|v| serde_json::from_value(v).ok())?;
            Some((var.trim_start_matches('$').to_string(), c))
        })
        .collect()
}

/// The engine's question for one ast-grep match.
pub fn engine_match(m: &AstMatch, conditions: &BTreeMap<String, Condition>) -> Match {
    Match {
        file: m.path.clone(),
        rule: m.rule.clone(),
        line: m.line,
        bindings: m
            .vars
            .iter()
            .map(|(k, (text, start))| {
                (
                    k.clone(),
                    Binding {
                        start: *start,
                        end: start + text.len(),
                        text: text.clone(),
                    },
                )
            })
            .collect(),
        conditions: conditions.clone(),
    }
}

impl TypeOracle for EngineOracle {
    fn confirm(
        &self,
        _root: &Path,
        rule: &Compiled,
        matches: &[AstMatch],
    ) -> (Vec<bool>, Vec<Note>) {
        let Some(lang) = engine_lang(&rule.rule.scope.language) else {
            return (
                vec![false; matches.len()],
                vec![
                    Note::new(
                        NoteKind::NotEnforced,
                        "not checked: no types engine for its language",
                    )
                    .for_rule(rule.id()),
                ],
            );
        };
        let conds = conditions(rule);
        let ms: Vec<Match> = matches.iter().map(|m| engine_match(m, &conds)).collect();
        let answer = self.client.types(&lang, &ms);
        forge_engine::judge(&lang, &ms, &answer, self.edit)
    }
}

/// The socket of the repository's daemon.
pub fn socket(root: &Path) -> Option<PathBuf> {
    let home = forge_home::Home::from_env().ok()?;
    let id = forge_home::RepoId::for_root(root).ok()?;
    Some(home.engine_socket(&id))
}

/// The daemon already running for `root`, for an edit-time check; `None` when none answers.
pub fn running(root: &Path) -> Option<EngineOracle> {
    let client = Client::new(&socket(root)?).with_timeout(Duration::from_millis(300));
    client
        .clone()
        .with_timeout(Duration::from_millis(100))
        .ping()
        .ok()?;
    Some(EngineOracle { client, edit: true })
}

fn engine_lang(language: &Language) -> Option<Lang> {
    forge_packs::language::engine(language.as_str()).map(Lang::new)
}

/// The languages whose active rules have `where` conditions (the engine confirms their matches).
pub fn typed_languages(rules: &[ActiveRule]) -> BTreeSet<Lang> {
    rules
        .iter()
        .filter(|a| target_of_rule(&a.rule).is_some_and(|t| t.where_.is_some()))
        .filter_map(|a| engine_lang(&a.rule.scope.language))
        .collect()
}

/// The languages whose active rules have a `typecheck` stage: the engine gives the edit-time
/// diagnostics of their files (§15.5).
pub fn typecheck_languages(rules: &[ActiveRule]) -> BTreeSet<Lang> {
    rules
        .iter()
        .filter(|a| {
            a.rule
                .enforce
                .iter()
                .any(|t| matches!(t, Target::Check(c) if c.stage == Stage::Typecheck))
        })
        .filter_map(|a| engine_lang(&a.rule.scope.language))
        .collect()
}

/// The languages an engine serves for these rules: the typed `where` rules' and the type
/// checks'.
pub fn engine_languages(rules: &[ActiveRule]) -> BTreeSet<Lang> {
    let mut out = typed_languages(rules);
    out.extend(typecheck_languages(rules));
    out
}

fn target_of_rule(rule: &Rule) -> Option<&forge_packs::model::AstGrepTarget> {
    target_of(rule)
}

/// The packages the active rules' `where` conditions name (their types stay known to ty).
fn asked_packages(rules: &[ActiveRule]) -> BTreeSet<String> {
    fn walk(c: &WhereCondition, out: &mut BTreeSet<String>) {
        match c {
            WhereCondition::Type(s) | WhereCondition::Declared(s) => {
                for spec in s.as_slice() {
                    for p in spec.package.iter().flat_map(|p| p.as_slice()) {
                        out.insert(p.clone());
                    }
                }
            }
            WhereCondition::Not(inner) => walk(inner, out),
            WhereCondition::Deprecated(_) => {}
        }
    }
    let mut out = BTreeSet::new();
    for a in rules {
        if let Some(w) = target_of_rule(&a.rule).and_then(|t| t.where_.as_ref()) {
            for c in w.values() {
                walk(c, &mut out);
            }
        }
    }
    out
}

/// The project's environment of an engine's language (its ecosystem's `environment`, §5.3):
/// its interpreter, prefix and package directories, and the interpreter's version.
fn environment(root: &Path, lang: &Lang) -> Option<Environment> {
    let eco = forge_packs::language::builtin()
        .iter()
        .find(|l| l.types.as_ref().is_some_and(|t| t.engine == lang.as_str()))
        .and_then(|l| l.ecosystem)?;
    let i = crate::environment::interpreter(root, eco)?;
    Some(Environment {
        exe: i.exe,
        prefix: i.prefix,
        packages: i.packages,
        version: i.version,
    })
}

/// The file role whose files' change restarts the types engine's servers (§15.3).
pub const TYPE_ENVIRONMENT: &str = "type-environment";

/// The engine's configuration for the active rules of `root`, and what it could not set up
/// (notes). `None` when no language the engine serves (typed rules, type checks) can have one
/// here. A language that is only type-checked loses only the edit-time diagnostics without its
/// engine (its check stage still runs and says what it misses), so only typed rules' losses are
/// notes.
pub fn config(
    root: &Path,
    rules: &[ActiveRule],
    roles: &Roles,
    tools: &dyn ToolResolver,
    download: bool,
    forge_version: &str,
) -> (Option<EngineConfig>, Vec<Note>) {
    let mut notes = Vec::new();
    let langs = engine_languages(rules);
    let typed = typed_languages(rules);
    let Some(socket) = socket(root) else {
        return (None, Vec::new());
    };
    let mut cfg = EngineConfig::new(root, socket);
    let adapters = crate::adapters::Adapters::of(root);
    let asked = asked_packages(rules);
    let ecosystems = forge_packs::ecosystem::builtin();
    for lang in &langs {
        let mut note = |n: Note| {
            if typed.contains(lang) {
                notes.push(n);
            }
        };
        // the tool serving it (its adapter's `types_engine`)
        let Some(adapter) = adapters.types_engine(lang.as_str()) else {
            continue;
        };
        let Some(section) = adapter.types_engine.clone() else {
            continue;
        };
        let mut server = ServerConfig {
            package_dirs: Vec::new(),
            section,
            command: Vec::new(),
            runtime: None,
            package: None,
            settings: serde_json::Value::Null,
        };
        let section = &server.section;
        // Forge's pinned release, where a server runs it
        let mut exe = None;
        let pinned = section
            .servers
            .iter()
            .any(|s| s.run.iter().any(|r| matches!(r, Run::Pinned(_))));
        if pinned {
            let Some(v) = adapter.pinned.as_deref() else {
                continue;
            };
            let cmd = if download {
                tools.ensure(&adapter.tool, v)
            } else {
                tools.pinned(&adapter.tool, v)
            };
            match cmd {
                Ok(cmd) => {
                    // the code may run it itself: only a tool that is one executable
                    if cmd.argv.len() == 1 && is_exe(&cmd.bin) {
                        exe = Some(cmd.bin.clone());
                    }
                    server.command = cmd.argv;
                }
                Err(why) => {
                    note(Note::new(
                        NoteKind::MissingTool,
                        format!(
                            "the {} types engine needs {}: {why}; the rules that ask for types are not checked",
                            section.label, adapter.tool
                        ),
                    ));
                    continue;
                }
            }
        }
        // the project's package it runs, installed at the root as its ecosystem says
        if let Some(p) = &section.package {
            let layout = ecosystems
                .environment(&p.ecosystem)
                .zip(ecosystems.installed(&p.ecosystem))
                .map(|(env, inst)| PackageLayout {
                    dir: env.dir.clone(),
                    manifest: inst.manifest.clone(),
                    version: inst.version.clone(),
                    name: inst.name.clone(),
                });
            // at the root, else in a workspace package (a project below the root)
            let dirs =
                forge_detect::facts::workspace_dirs(root, &forge_detect::list_repo_files(root));
            let installed = layout.as_ref().is_some_and(|l| {
                forge_engine::types::find_package(root, &p.name, l)
                    .or_else(|| forge_engine::types::in_packages(root, &dirs, &p.name, l))
                    .is_some()
            });
            if !installed {
                note(Note::new(NoteKind::MissingTool, p.missing.clone()));
                continue;
            }
            server.package = layout;
            server.package_dirs = dirs;
        }
        server.runtime = section.runtimes.iter().find_map(|r| tools.on_path(r));
        // the active rules' levels where the project does not configure the tool itself
        let own = if adapter.own_config.is_some()
            && !forge_detect::place::configures(&adapter, root, root)
        {
            crate::adapters::own_config_lines(&adapter, crate::checker::tool_targets(rules))
        } else {
            Vec::new()
        };
        if let Some(configure) =
            forge_ecosystems::types_code(&section.code).and_then(|c| c.configure)
        {
            let env = environment(root, lang);
            let done = configure(&Context {
                root,
                section,
                command: &server.command,
                exe: exe.as_deref(),
                environment: env.as_ref(),
                asked: &asked,
                rules: &own,
            });
            for f in done.failures {
                note(Note::new(NoteKind::ForgeFailure, f));
            }
            server.settings = done.settings;
        }
        cfg.servers.insert(lang.clone(), server);
    }
    if cfg.servers.is_empty() {
        return (None, notes);
    }
    cfg.restart = roles.patterns(TYPE_ENVIRONMENT).to_vec();
    let want = serde_json::json!({
        "forge": forge_version,
        "servers": cfg.servers,
        "restart": cfg.restart,
    });
    cfg.want = forge_engine_want(&want.to_string());
    if let Ok(home) = forge_home::Home::from_env()
        && let Ok(id) = forge_home::RepoId::for_root(root)
    {
        cfg.log = Some(home.repo_state_dir(&id).join("engine.log"));
    }
    (Some(cfg), notes)
}

fn forge_engine_want(text: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Where the configuration of `root`'s engine is written for `forge engine serve --config`.
fn config_file(root: &Path) -> Option<PathBuf> {
    let home = forge_home::Home::from_env().ok()?;
    let id = forge_home::RepoId::for_root(root).ok()?;
    Some(home.repo_state_dir(&id).join("engine.json"))
}

/// The engine for a check that may wait for it (`forge check`, Stop) or for a session (the
/// detached start after SessionStart, which registers `session`): the daemon running with this
/// configuration, or one started now (`<exe> engine serve --config <file>`). `None` and notes
/// when it cannot be had: the typed rules are then not checked.
///
/// A session's engine also serves the type checks (their edit-time diagnostics); a check only
/// asks it about typed rules, so without one it does not start (or wait for) an engine.
#[allow(clippy::too_many_arguments)]
pub fn start(
    root: &Path,
    rules: &[ActiveRule],
    roles: &Roles,
    tools: &dyn ToolResolver,
    download: bool,
    exe: &Path,
    forge_version: &str,
    session: Option<&str>,
) -> (Option<EngineOracle>, Vec<Note>) {
    let needed = match session {
        Some(_) => engine_languages(rules),
        None => typed_languages(rules),
    };
    if needed.is_empty() {
        return (None, Vec::new());
    }
    let (cfg, mut notes) = config(root, rules, roles, tools, download, forge_version);
    let Some(cfg) = cfg else {
        return (None, notes);
    };
    if let Some(log) = &cfg.log
        && let Some(dir) = log.parent()
    {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Some(dir) = forge_engine::socket_addr(&cfg.socket).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Some(file) = config_file(root) else {
        return (None, notes);
    };
    let written = file
        .parent()
        .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && serde_json::to_vec(&cfg)
            .ok()
            .is_some_and(|b| write_atomic(&file, &b));
    if !written {
        notes.push(Note::new(
            NoteKind::ForgeFailure,
            format!(
                "the types engine's configuration could not be written ({}); the rules that ask for types are not checked",
                file.display()
            ),
        ));
        return (None, notes);
    }
    let started = forge_engine::ensure(&cfg, session, Duration::from_secs(60), || {
        forge_engine::spawn_detached(
            Command::new(exe)
                .args(["engine", "serve", "--config"])
                .arg(&file)
                .current_dir(root),
        )
    });
    match started {
        Ok(client) => (
            Some(EngineOracle {
                client: client.with_timeout(Duration::from_secs(60)),
                edit: false,
            }),
            notes,
        ),
        Err(e) => {
            notes.push(Note::new(
                NoteKind::ForgeFailure,
                format!("the types engine did not start ({e}); the rules that ask for types are not checked"),
            ));
            (None, notes)
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> bool {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

/// `forge engine serve --config <file>`: runs the daemon with the configuration [`start`] wrote.
pub fn serve(file: &Path) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let cfg: EngineConfig = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    forge_engine::serve(cfg, forge_ecosystems::types_code)
}

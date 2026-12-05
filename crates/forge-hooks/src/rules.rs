//! What a hook needs from the active rules, cached in the state directory so a hook does not load
//! the packs: the guard rules, the languages with typed rules, the facts the guard reads, and the
//! repository's own commands' grammars.
//!
//! The cache is keyed by the lock's size and mtime, by the packaging files at the root (the files
//! of the role `packaging-files`: `uv.lock`, `pyproject.toml`, …, whose patterns the cache itself
//! holds) and by the repository's own adapters (`.forge/adapters/`), checked with two directory
//! reads: no parse, no plan while none changed. A change plans the repository again, so the guard follows the packs active now (a
//! project that moved from Poetry to uv during the session).

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use forge_engine::Lang;
use forge_guard::{GuardRule, GuardSet, GuardSpec};
use forge_packs::Rule;
use forge_packs::model::{Stage, Target};
use serde::{Deserialize, Serialize};

use crate::state;

/// A guard rule as the cache stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredGuardRule {
    pub id: String,
    pub description: String,
    #[serde(default)]
    pub review: Option<String>,
    pub targets: Vec<GuardSpec>,
}

impl From<GuardRule> for StoredGuardRule {
    fn from(r: GuardRule) -> Self {
        StoredGuardRule {
            id: r.id,
            description: r.description,
            review: r.review,
            targets: r.targets,
        }
    }
}

impl From<StoredGuardRule> for GuardRule {
    fn from(r: StoredGuardRule) -> Self {
        GuardRule {
            id: r.id,
            description: r.description,
            review: r.review,
            targets: r.targets,
        }
    }
}

/// A permission target the PreToolUse hook decides (`via: hook`), as the cache stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredFileRule {
    pub id: String,
    /// `deny` or `ask`.
    pub decision: String,
    /// The Claude Code permission rule: `Edit(**/pnpm-lock.yaml)`.
    pub rule: String,
    /// What the agent reads: the target's reason, else the rule's description.
    pub reason: String,
    pub review: Option<String>,
}

/// The hook-decided permission targets of `rules` (a behaviour rule's are decided apart).
pub fn file_rules<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> Vec<StoredFileRule> {
    let mut out = Vec::new();
    for r in rules.into_iter().filter(|r| !r.is_behaviour()) {
        for t in &r.enforce {
            if let Target::Permission(p) = t
                && p.via == forge_packs::model::PermissionVia::Hook
            {
                out.push(StoredFileRule {
                    id: r.id.clone(),
                    decision: p.decision.to_string(),
                    rule: p.rule.clone(),
                    reason: p.reason.clone().unwrap_or_else(|| r.description.clone()),
                    review: r.review.clone(),
                });
            }
        }
    }
    out
}

/// A behaviour rule (§6.2): its history, its `files` roles replaced by their patterns, and its
/// guard and hook-decided permission targets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredBehaviourRule {
    pub id: String,
    pub description: String,
    #[serde(default)]
    pub review: Option<String>,
    #[serde(default)]
    pub history: Option<forge_packs::model::History>,
    pub targets: Vec<Target>,
}

/// The behaviour rules of `rules`, their history's roles expanded by `roles`.
pub fn behaviour_rules<'a>(
    rules: impl IntoIterator<Item = &'a Rule>,
    roles: &forge_check::scope::Roles,
) -> Vec<StoredBehaviourRule> {
    rules
        .into_iter()
        .filter(|r| r.is_behaviour())
        .map(|r| {
            let mut history = r.history.clone();
            for c in history.iter_mut().flat_map(|h| {
                h.count
                    .iter_mut()
                    .flat_map(|k| k.calls.iter_mut())
                    .chain(h.reset.iter_mut())
            }) {
                if let Some(f) = &mut c.files {
                    *f = roles.expand(f);
                }
            }
            StoredBehaviourRule {
                id: r.id.clone(),
                description: r.description.clone(),
                review: r.review.clone(),
                history,
                targets: r
                    .enforce
                    .iter()
                    .filter(|t| match t {
                        Target::Guard(_) => true,
                        Target::Permission(p) => p.via == forge_packs::model::PermissionVia::Hook,
                        _ => false,
                    })
                    .cloned()
                    .collect(),
            }
        })
        .collect()
}

/// What the hooks know of the active rules.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HookCache {
    /// Forge's version and its packs' build: another build rebuilds the cache.
    pub build: String,
    pub lock_meta: String,
    pub rule_set: String,
    pub guard: Vec<StoredGuardRule>,
    /// The permission targets the PreToolUse hook decides on file tools (`via: hook`).
    pub files: Vec<StoredFileRule>,
    /// The behaviour rules, which the PreToolUse hook decides from the session's calls.
    #[serde(default)]
    pub behaviour: Vec<StoredBehaviourRule>,
    /// Languages whose typed rules are active (the types engine starts for them).
    pub typed: Vec<Lang>,
    /// Languages whose type check is active (the edit-time typecheck asks the engine).
    #[serde(default)]
    pub typecheck: Vec<Lang>,
    /// The active rule ids.
    pub rules: Vec<String>,
    #[serde(default)]
    pub facts_key: Option<String>,
    /// The root's facts the active guard targets read (`package-manager`'s `fact`: `python.pm`).
    #[serde(default)]
    pub facts: std::collections::BTreeMap<String, String>,
    /// The repository's own commands' grammars (§9.7: its adapters'), by command name, with the
    /// built-in ones; None: a built-in command its adapter replaced without it. Empty with no
    /// local adapter.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub grammar: std::collections::BTreeMap<String, Option<forge_packs::cli::Cli>>,
    /// The tools whose adapter puts Forge's copy on the agent's PATH at session start, the
    /// root's facts holding (`session_path`).
    #[serde(default)]
    pub path_tools: Vec<String>,
    /// The active rules' `after_edit` actions, which the edit hook runs (§8.7).
    #[serde(default)]
    pub after_edit: Vec<forge_packs::model::AfterEdit>,
    /// The rules files the lock records (`.claude/rules/…`): what the agent was given.
    #[serde(default)]
    pub rules_files: Vec<String>,
    /// The active capabilities (§20.2, gate 1), by id.
    #[serde(default)]
    pub capabilities: Vec<forge_packs::model::Capability>,
    /// The patterns of the role `installed-dependencies`: files the edit-time checks never look
    /// at.
    #[serde(default)]
    pub excluded: Vec<String>,
    /// The patterns of the role `packaging-files`: the files at the root that key the cache.
    #[serde(default)]
    pub packaging: Vec<String>,
}

impl HookCache {
    pub fn guard_set(&self) -> Option<GuardSet> {
        GuardSet::new_lazy(self.guard.iter().cloned().map(GuardRule::from).collect()).ok()
    }

    /// The commands' grammars the guard reads: the built-in ones, with the repository's.
    pub fn grammar(&self) -> std::sync::Arc<forge_packs::cli::Commands> {
        if self.grammar.is_empty() {
            forge_packs::cli::Commands::builtin()
        } else {
            std::sync::Arc::new(forge_packs::cli::Commands::with_local(self.grammar.clone()))
        }
    }
}

/// The repository's own adapters (`.forge/adapters/`), by name, size and mtime: a change gives the
/// hooks' cache another key, so their commands' grammars are read again.
pub fn adapters_key(root: &Path) -> String {
    let mut keys: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join(forge_packs::adapter::LOCAL_ADAPTERS_DIR)) {
        for e in rd.flatten() {
            if let (Some(name), Some(m)) = (e.file_name().to_str(), meta_key(&e.path())) {
                keys.push(format!("{name}={m}"));
            }
        }
    }
    keys.sort();
    keys.join(";")
}

/// The key of the files at `root` the cache follows: its packaging files and its own adapters.
fn root_key(root: &Path, packaging: &[String]) -> String {
    let adapters = adapters_key(root);
    // who each rule is enforced for: the project's decisions and this person's (§5.1)
    let decisions: Vec<String> = ["forge.yaml", forge_packs::LOCAL_CONFIG]
        .iter()
        .filter_map(|f| meta_key(&root.join(f)).map(|m| format!("{f}={m}")))
        .collect();
    let facts = format!("{}|{}", facts_key(root, packaging), decisions.join(";"));
    if adapters.is_empty() {
        facts
    } else {
        format!("{facts}|{adapters}")
    }
}

fn build_id() -> String {
    format!("{} {}", env!("CARGO_PKG_VERSION"), forge_packs::BUILD_ID)
}

fn meta_key(path: &Path) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    let t = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some(format!("{}:{t}", m.len()))
}

/// The packaging files at the root (the entries whose name matches one of `patterns`), by name,
/// size and mtime.
pub fn facts_key(root: &Path, patterns: &[String]) -> String {
    let globs = forge_packs::glob::Globs::new(patterns);
    let mut keys: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let name = e.file_name();
            let Some(name) = name.to_str() else { continue };
            if globs.matches(name) {
                if let Some(m) = meta_key(&e.path()) {
                    keys.push(format!("{name}={m}"));
                }
            }
        }
    }
    keys.sort();
    keys.join(";")
}

/// The languages the active rules type-check or ask types for.
pub fn typed_languages<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> Vec<Lang> {
    languages(rules, true)
}

/// The languages whose type check (a `typecheck` stage) is active.
pub fn typecheck_languages<'a>(rules: impl IntoIterator<Item = &'a Rule>) -> Vec<Lang> {
    languages(rules, false)
}

fn languages<'a>(rules: impl IntoIterator<Item = &'a Rule>, with_where: bool) -> Vec<Lang> {
    let mut out = Vec::new();
    for r in rules {
        let Some(lang) = forge_packs::language::engine(r.scope.language.as_str()).map(Lang::new)
        else {
            continue;
        };
        let typed = r.enforce.iter().any(|t| match t {
            Target::AstGrep(a) => with_where && a.where_.as_ref().is_some_and(|w| !w.is_empty()),
            Target::Check(c) => c.stage == Stage::Typecheck,
            _ => false,
        });
        if typed && !out.contains(&lang) {
            out.push(lang);
        }
    }
    out.sort();
    out
}

/// Where a level's rules come from.
pub struct Source<'a> {
    /// The lock naming the active rules.
    pub lock: PathBuf,
    /// The repository (its local packs, its facts); None at user level.
    pub repo: Option<&'a Path>,
    /// The parsed-pack cache directory.
    pub packs_cache: Option<PathBuf>,
}

/// The cache of `source`, rebuilt when the lock or the facts changed. None when there is no lock
/// (nothing applied) or the rules cannot be loaded; the hooks then do nothing.
pub fn load(state_dir: &Path, source: &Source) -> Option<HookCache> {
    let meta = meta_key(&source.lock)?;
    let file = state_dir.join("hook-cache.json");
    let cache: HookCache = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let build = build_id();
    let fk = source.repo.map(|r| root_key(r, &cache.packaging));
    if cache.build == build && cache.lock_meta == meta && cache.facts_key == fk {
        return Some(cache);
    }
    let text = std::fs::read_to_string(&source.lock).ok()?;
    let lock = forge_render::lock::Lock::parse(&text).ok()?;
    let mut fresh = rebuild(source, &lock)?;
    fresh.build = build;
    fresh.lock_meta = meta;
    fresh.rule_set = lock.rule_set.clone();
    fresh.facts_key = source.repo.map(|r| root_key(r, &fresh.packaging));
    fresh.rules_files = lock
        .files
        .keys()
        .filter(|f| f.starts_with(".claude/rules/"))
        .cloned()
        .collect();
    if state::ensure_dir(state_dir) {
        if let Ok(b) = serde_json::to_vec(&fresh) {
            state::write_atomic(&file, &b);
        }
    }
    Some(fresh)
}

/// The active rules: at user level, the lock's. In a repository, the rules a plan of the
/// repository as it is now selects (packaging files created or removed during the session
/// change the packs, as they do for the checks, §10.1), with the lock deciding for the packs it
/// records: a rule of a pack the lock records is active only if the lock records it too; a pack
/// the lock does not record gives the rules the plan selects. A plan that fails falls back to
/// the lock's rules.
fn rebuild(source: &Source, lock: &forge_render::lock::Lock) -> Option<HookCache> {
    let opts = forge_packs::Options {
        cache_dir: source.packs_cache.as_deref(),
    };
    let set = forge_packs::load(source.repo, opts).ok()?;
    let all = || {
        set.packs
            .values()
            .flat_map(|p| p.rules.iter())
            .chain(set.local_rules.iter())
    };
    let by_lock = || -> Vec<&Rule> { all().filter(|r| lock.rules.contains_key(&r.id)).collect() };
    let caps_by_lock = || -> Vec<forge_packs::model::Capability> {
        lock.capabilities
            .keys()
            .filter_map(|id| set.capability(id).cloned())
            .collect()
    };
    let defaults = || -> Roles {
        set.roles
            .keys()
            .map(|r| {
                (
                    r.clone(),
                    forge_packs::roles::default_patterns(&set.roles, r),
                )
            })
            .collect()
    };
    let (active, root_facts, capabilities, roles) = match source.repo {
        None => (by_lock(), RootFacts::new(), Vec::new(), defaults()),
        Some(repo) => match plan_now(repo, &set) {
            Err(_) => (by_lock(), pm_facts(repo), caps_by_lock(), defaults()),
            Ok((now, facts, caps, roles, mine)) => {
                // the rules of the packs the lock records, and the local rules: the lock's, and
                // this person's own (never in the shared lock)
                let decided: Vec<&str> = set
                    .packs
                    .values()
                    .filter(|p| p.rules.iter().any(|r| lock.rules.contains_key(&r.id)))
                    .flat_map(|p| p.rules.iter())
                    .chain(set.local_rules.iter())
                    .map(|r| r.id.as_str())
                    .collect();
                let active = all()
                    .filter(|r| now.contains(&r.id))
                    .filter(|r| {
                        lock.rules.contains_key(&r.id)
                            || !decided.contains(&r.id.as_str())
                            || mine.contains(&r.id)
                    })
                    .collect();
                (active, facts, caps, roles)
            }
        },
    };
    // a local rule with a pack rule's id replaces it
    let mut active = active;
    let local: Vec<&str> = set.local_rules.iter().map(|r| r.id.as_str()).collect();
    active.retain(|r| {
        set.local_rules.iter().any(|l| std::ptr::eq(l, *r)) || !local.contains(&r.id.as_str())
    });
    let role = |r: &str| roles.get(r).cloned().unwrap_or_default();
    let fact = |name: &str| root_facts.get(name).cloned();
    // Forge's copies on the agent's PATH: where their adapter's `session_path` holds (uv), and
    // every provisioned tool with executables of its own there that an active check runs (ty,
    // ruff: the agent runs what Forge runs)
    let run: std::collections::BTreeSet<String> = active
        .iter()
        .flat_map(|r| r.enforce.iter())
        .filter_map(|t| match t {
            forge_packs::model::Target::Check(c) => Some(c),
            _ => None,
        })
        .flat_map(|c| c.commands())
        .flat_map(forge_check::probe::do_tools)
        .collect();
    let path_tools = match source.repo {
        None => Vec::new(),
        Some(repo) => {
            let adapters = forge_packs::adapter::Adapters::of(repo);
            adapters
                .entries()
                .into_iter()
                .filter_map(|e| adapters.get(&e.tool))
                .filter(|a| {
                    a.session_path
                        .as_ref()
                        .is_some_and(|p| p.holds(&root_facts))
                        || (run.contains(&a.tool)
                            && a.provision.as_ref().is_some_and(|p| !p.path.is_empty()))
                })
                .map(|a| a.tool.clone())
                .collect()
        }
    };
    let behaviour = behaviour_rules(
        active.iter().copied(),
        &forge_check::scope::Roles::from_map(roles.clone()),
    );
    let guard: Vec<StoredGuardRule> = active
        .iter()
        .filter_map(|r| forge_guard::converted::rule(r))
        .map(StoredGuardRule::from)
        .collect();
    // the facts the guard's targets read
    let facts = guard
        .iter()
        .flat_map(|r| r.targets.iter().filter_map(|t| t.fact.as_deref()))
        .filter_map(|f| fact(f).map(|v| (f.to_string(), v)))
        .collect();
    let grammar = match source.repo {
        // read now, not the process's copy: the cache is rebuilt because they may have changed
        Some(repo) => forge_packs::adapter::Adapters::load(repo)
            .map(|a| forge_packs::cli::Commands::of(&a).local)
            .unwrap_or_default(),
        None => Default::default(),
    };
    Some(HookCache {
        guard,
        files: file_rules(active.iter().copied()),
        behaviour,
        typed: typed_languages(active.iter().copied()),
        typecheck: typecheck_languages(active.iter().copied()),
        rules: active.iter().map(|r| r.id.clone()).collect(),
        facts,
        grammar,
        path_tools,
        after_edit: active.iter().filter_map(|r| r.after_edit.clone()).collect(),
        capabilities,
        excluded: role(EXCLUDED),
        packaging: role(PACKAGING),
        ..HookCache::default()
    })
}

/// The role of the files the edit-time checks never look at.
const EXCLUDED: &str = forge_check::scope::INSTALLED_DEPENDENCIES;
/// The role of the packaging files whose change plans the rules again.
const PACKAGING: &str = "packaging-files";

/// Roles' effective patterns, by name.
type Roles = std::collections::BTreeMap<String, Vec<String>>;

/// The root's facts.
type RootFacts = std::collections::BTreeMap<String, String>;

/// The rule ids a plan of `repo` as it is now selects, and the root's package-manager facts.
/// What a plan of the repository as it is now selects: the active rule ids, the root's facts,
/// the active capabilities, and every role's effective patterns.
/// The active rules, the root's facts, the capabilities, the roles, and the rules enforced for
/// this person only (§5.1).
type Now = (
    Vec<String>,
    RootFacts,
    Vec<forge_packs::model::Capability>,
    Roles,
    Vec<String>,
);

fn plan_now(repo: &Path, set: &forge_packs::PackSet) -> Result<Now, String> {
    let config = forge_packs::load_project_config(repo).map_err(|e| e.to_string())?;
    let sel = forge_check::select::project(repo, set, config.as_ref())?;
    Ok((
        sel.plan
            .active
            .iter()
            .map(|st| st.rule.id.clone())
            .collect(),
        sel.facts.root.facts.clone(),
        sel.plan.capabilities.clone(),
        set.roles
            .keys()
            .map(|r| (r.clone(), sel.roles.patterns(r).to_vec()))
            .collect(),
        sel.plan
            .active
            .iter()
            .filter(|st| st.just_me)
            .map(|st| st.rule.id.clone())
            .collect(),
    ))
}

/// The root's facts (none when they cannot be read).
pub fn pm_facts(repo: &Path) -> RootFacts {
    let files = forge_detect::list_repo_files(repo);
    match forge_detect::read_project_facts(repo, &files) {
        Ok(f) => f.root.facts,
        Err(_) => RootFacts::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_rules_round_trip() {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).unwrap();
        let rules: Vec<StoredGuardRule> = set
            .packs
            .values()
            .flat_map(|p| p.rules.iter())
            .filter_map(forge_guard::converted::rule)
            .map(StoredGuardRule::from)
            .collect();
        assert!(rules.len() > 10);
        let json = serde_json::to_vec(&rules).unwrap();
        let back: Vec<StoredGuardRule> = serde_json::from_slice(&json).unwrap();
        assert_eq!(back, rules);
        GuardSet::new(back.into_iter().map(GuardRule::from).collect()).unwrap();
    }

    #[test]
    fn the_facts_key_follows_the_packaging_files_role() {
        let t = tempfile::tempdir().unwrap();
        for f in ["uv.lock", "requirements-dev.txt", "README.md", "deps.cfg"] {
            std::fs::write(t.path().join(f), "x").unwrap();
        }
        let set = forge_packs::load_builtin(forge_packs::Options::default()).unwrap();
        let packaging = forge_packs::roles::default_patterns(&set.roles, PACKAGING);
        let names = |key: String| -> Vec<String> {
            key.split(';')
                .map(|k| k.split('=').next().unwrap_or("").to_string())
                .collect()
        };
        assert_eq!(
            names(facts_key(t.path(), &packaging)),
            ["requirements-dev.txt", "uv.lock"]
        );
        // a project's own packaging file, through forge.yaml `files:`
        assert_eq!(
            names(facts_key(t.path(), &["deps.cfg".into()])),
            ["deps.cfg"]
        );
    }
}

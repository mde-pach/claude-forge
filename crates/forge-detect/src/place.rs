//! Where things apply in a repository (§5.1): which audited tools are
//! configured where, in which workspace packages a pack was detected, where a rule's version
//! gate holds, and where a check runs.

use std::collections::BTreeMap;
use std::path::Path;

use std::sync::Arc;

use forge_packs::PackSet;
use forge_packs::adapter::{Adapter, Adapters, ToolConfig};
use forge_packs::model::{AstGrepTarget, CheckTarget, Level, Rule};

use crate::activate::{Activation, detect_pack};
use crate::deps::read_toml;
use crate::facts::{DepFacts, ProjectFacts};
use crate::tools::{audited_tools, per_package};

/// Where a project configures a tool (its adapter's `config`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigFound {
    /// One of the tool's own files (`ruff.toml`, `ty.toml`).
    File(String),
    /// Its table in a shared file (`pyproject.toml`'s `[tool.ruff]`).
    Table,
}

/// The configuration a tool would read for `dir`, looking up to `root` as the tool does: one of
/// its `files`, else its `table` in that file (a file without the table ends the search when
/// the adapter says so), or the first of its `places` that holds. `None`: the project leaves the tool to its defaults, so Forge's own
/// runs of it pass what the active rules expect (§11.2).
pub fn tool_config(c: &ToolConfig, dir: &Path, root: &Path) -> Option<ConfigFound> {
    let mut d = dir;
    loop {
        if let Some(f) = c.files.iter().find(|f| d.join(f).is_file()) {
            return Some(ConfigFound::File(f.clone()));
        }
        if let Some(t) = &c.table {
            let file = d.join(&t.file);
            if file.is_file() {
                let pointer = format!("/{}", t.key.replace('.', "/"));
                if read_toml(&file).is_some_and(|v| v.pointer(&pointer).is_some()) {
                    return Some(ConfigFound::Table);
                }
                if t.ends_search {
                    return None;
                }
            }
        }
        for p in &c.places {
            let file = d.join(&p.file);
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let holds = p.always
                || match (&p.section, &p.table) {
                    (Some(s), _) => text.lines().any(|l| l.trim() == format!("[{s}]")),
                    (None, Some(t)) => {
                        let pointer = format!("/{}", t.replace('.', "/"));
                        read_toml(&file).is_some_and(|v| v.pointer(&pointer).is_some())
                    }
                    (None, None) => true,
                };
            if holds {
                return Some(ConfigFound::File(p.file.clone()));
            }
        }
        if d == root {
            return None;
        }
        d = d.parent()?;
    }
}

/// Whether the project configures `a`'s tool itself for `dir` (a tool without a config notion:
/// yes).
pub fn configures(a: &Adapter, dir: &Path, root: &Path) -> bool {
    a.config
        .as_ref()
        .is_none_or(|c| tool_config(c, dir, root).is_some())
}

#[derive(Debug, Clone, Copy, Default)]
struct ToolHere {
    config: bool,
    dep: bool,
}

/// Each audited tool here: whether `dir` has one of its places' files (or sources without a
/// packaging file), and whether it depends on the tool.
fn tools_in(dir: &Path, deps: &DepFacts, audited: &[Arc<Adapter>]) -> BTreeMap<String, ToolHere> {
    let has = |f: &String| dir.join(f).exists();
    let mut out = BTreeMap::new();
    for a in audited {
        let Some(audit) = &a.audit else { continue };
        let p = &audit.places;
        let sources = p
            .sources
            .as_ref()
            .is_some_and(|s| !s.without.iter().any(has) && deps.sources(&s.files));
        let dep = p
            .deps
            .npm
            .as_ref()
            .is_some_and(|n| deps.npm.contains_key(n))
            || p.deps
                .pypi
                .as_ref()
                .is_some_and(|n| deps.pypi.contains_key(n));
        out.insert(
            a.tool.clone(),
            ToolHere {
                config: p.files.iter().any(has) || sources,
                dep,
            },
        );
    }
    out
}

/// Where each audited tool is configured or depended on: "" for the root, else workspace
/// package directories. A root that only depends on a tool does not count when a workspace
/// package has the tool's config file.
pub fn tool_places(
    repo: &Path,
    facts: &ProjectFacts,
    adapters: &Adapters,
) -> BTreeMap<String, Vec<String>> {
    let audited: Vec<Arc<Adapter>> = adapters
        .entries()
        .into_iter()
        .filter(|e| e.audit)
        .filter_map(|e| adapters.get(&e.tool))
        .collect();
    let root = tools_in(repo, &facts.root, &audited);
    let ws: Vec<(&str, BTreeMap<String, ToolHere>)> = facts
        .workspaces
        .iter()
        .map(|w| (w.dir.as_str(), tools_in(&repo.join(&w.dir), w, &audited)))
        .collect();
    let mut out = BTreeMap::new();
    for (t, r) in &root {
        let at_root = r.config || (r.dep && !ws.iter().any(|(_, w)| w[t].config));
        let mut places = Vec::new();
        if at_root {
            places.push(String::new());
        }
        places.extend(
            ws.iter()
                .filter(|(_, w)| w[t].config || w[t].dep)
                .map(|(d, _)| d.to_string()),
        );
        out.insert(t.clone(), places);
    }
    out
}

/// The repository a plan places rules in.
pub struct Site<'a> {
    pub set: &'a PackSet,
    pub facts: Option<&'a ProjectFacts>,
    pub active: &'a Activation,
    /// Where each audited tool is configured (project level).
    pub places: Option<BTreeMap<String, Vec<String>>>,
    /// The repository's tool adapters (§16).
    pub adapters: Arc<Adapters>,
}

impl<'a> Site<'a> {
    pub fn new(
        level: Level,
        repo: &Path,
        set: &'a PackSet,
        facts: Option<&'a ProjectFacts>,
        active: &'a Activation,
    ) -> Site<'a> {
        let adapters = match level {
            Level::Project => Adapters::of(repo),
            Level::User => Adapters::builtin(),
        };
        let places = match (level, facts) {
            (Level::Project, Some(f)) => Some(tool_places(repo, f, &adapters)),
            _ => None,
        };
        Site {
            set,
            facts: if level == Level::Project { facts } else { None },
            active,
            places,
            adapters,
        }
    }

    fn workspaces(&self) -> &'a [DepFacts] {
        self.facts.map(|f| f.workspaces.as_slice()).unwrap_or(&[])
    }

    /// Whether an audited tool is configured anywhere.
    pub fn tool_present(&self, t: &str) -> bool {
        self.places
            .as_ref()
            .is_some_and(|p| p.get(t).is_some_and(|v| !v.is_empty()))
    }

    /// Where each audited tool's audits run: its places, or the root when it has none.
    pub fn tool_dirs(&self, t: &str) -> Vec<String> {
        match self.places.as_ref().and_then(|p| p.get(t)) {
            Some(v) if !v.is_empty() => v.clone(),
            _ => vec![String::new()],
        }
    }

    /// The workspace packages where a pack was detected, or `None` when it applies to the
    /// whole repository (detected at the root, added in forge.yaml, required, a parent of an
    /// added pack, or a local rule's pack outside the tree).
    pub fn pack_dirs(&self, id: &str) -> Option<Vec<String>> {
        let pack = self.set.packs.get(id)?;
        let facts = self.facts?;
        if facts.workspaces.is_empty()
            || self.active.why(id) != Some("detected")
            || detect_pack(pack, &facts.root)
        {
            return None;
        }
        Some(
            facts
                .workspaces
                .iter()
                .filter(|w| detect_pack(pack, w))
                .map(|w| w.dir.clone())
                .collect(),
        )
    }

    /// The places a pack's context conditions are judged in: the root ("") and the workspace
    /// packages where the pack is detected; the root alone when it is detected nowhere (added
    /// in forge.yaml, required, a parent of an added pack). A condition such as
    /// `python.pm: none` is then never judged in a package the pack does not apply to.
    pub fn pack_places(&self, id: &str) -> Vec<String> {
        let (Some(pack), Some(facts)) = (self.set.packs.get(id), self.facts) else {
            return vec![String::new()];
        };
        let mut out: Vec<String> = Vec::new();
        if detect_pack(pack, &facts.root) {
            out.push(String::new());
        }
        out.extend(
            facts
                .workspaces
                .iter()
                .filter(|w| detect_pack(pack, w))
                .map(|w| w.dir.clone()),
        );
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// Where a rule applies: its pack's places, narrowed to those where its version gate
    /// holds. `Some([])`: the gate holds nowhere.
    pub fn rule_dirs(&self, rule: &Rule) -> Option<Vec<String>> {
        let where_ = self.pack_dirs(&rule.pack);
        let (Some(when), Some(facts)) = (&rule.when, self.facts) else {
            return where_;
        };
        let holds = |f: &DepFacts| when.deps.iter().all(|d| f.dep_matches(d));
        match where_ {
            Some(dirs) => Some(
                facts
                    .workspaces
                    .iter()
                    .filter(|w| dirs.contains(&w.dir) && holds(w))
                    .map(|w| w.dir.clone())
                    .collect(),
            ),
            None if holds(&facts.root) => None,
            None => Some(
                facts
                    .workspaces
                    .iter()
                    .filter(|w| holds(w))
                    .map(|w| w.dir.clone())
                    .collect(),
            ),
        }
    }

    /// Whether the rule's version gate leaves it out everywhere.
    pub fn gated_out(&self, rule: &Rule) -> bool {
        rule.when.is_some()
            && self.facts.is_some()
            && self.rule_dirs(rule).is_some_and(|d| d.is_empty())
    }

    /// The packages an ast-grep target with `needs` lacks where the rule applies.
    pub fn missing_needs(&self, rule: &Rule, t: &AstGrepTarget) -> Vec<String> {
        let Some(needs) = &t.needs else {
            return Vec::new();
        };
        let Some(facts) = self.facts else {
            return needs.iter().map(|n| n.name.clone()).collect();
        };
        let dirs = self.rule_dirs(rule);
        let spec = |n: &forge_packs::model::Need| forge_packs::model::DepSpec {
            ecosystem: n.ecosystem,
            name: n.name.clone(),
            version: None,
        };
        needs
            .iter()
            .filter(|n| match &dirs {
                Some(d) => !self
                    .workspaces()
                    .iter()
                    .filter(|w| d.contains(&w.dir))
                    .all(|w| w.dep_matches(&spec(n))),
                None => !std::iter::once(&facts.root)
                    .chain(facts.workspaces.iter())
                    .any(|w| w.dep_matches(&spec(n))),
            })
            .map(|n| n.name.clone())
            .collect()
    }

    /// Where a check runs: at the root (`dirs: None`), or in workspace packages; `absent`: the
    /// audited tools it needs that are configured nowhere it could run.
    pub fn check_place(&self, rule: &Rule, t: &CheckTarget) -> CheckPlace {
        let audited = audited_tools(&self.adapters, t);
        let absent: Vec<String> = audited
            .iter()
            .filter(|x| !self.tool_present(x))
            .cloned()
            .collect();
        let (Some(places), Some(_)) = (&self.places, self.facts) else {
            return CheckPlace { dirs: None, absent };
        };
        if !absent.is_empty() || self.workspaces().is_empty() || !per_package(&self.adapters, t) {
            return CheckPlace { dirs: None, absent };
        }
        let where_ = self.rule_dirs(rule);
        if where_.is_none()
            && audited.iter().all(|x| {
                places
                    .get(x)
                    .is_some_and(|p| p.iter().any(|d| d.is_empty()))
            })
        {
            return CheckPlace::default();
        }
        let dirs: Vec<String> = self
            .workspaces()
            .iter()
            .filter(|w| {
                where_.as_ref().is_none_or(|d| d.contains(&w.dir))
                    && audited
                        .iter()
                        .all(|x| places.get(x).is_some_and(|p| p.contains(&w.dir)))
            })
            .map(|w| w.dir.clone())
            .collect();
        if dirs.is_empty() {
            CheckPlace {
                dirs: None,
                absent: audited,
            }
        } else {
            CheckPlace {
                dirs: Some(dirs),
                absent: Vec::new(),
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckPlace {
    pub dirs: Option<Vec<String>>,
    pub absent: Vec<String>,
}

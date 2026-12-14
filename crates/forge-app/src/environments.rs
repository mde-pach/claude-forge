//! Each unit's environment of each ecosystem, found the way its package manager finds it (spec 03.66–03.70): the
//! unit's manager entry (or the ecosystem's own lookup) tries its ways in order; the path found goes through the
//! ecosystem's probe. Found once per command for every unit, then read by every consumer through [`FactsUnits`]
//! (tool resolution, servers, base copies, installed versions, `forge status`).
//!
//! [`FactsUnits`]: crate::wiring::FactsUnits

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::glob::{Dialect, Glob, Hidden};
use forge_core::world::World;
use forge_core::world::proc::Invocation;
use forge_model::{FactValue, Judge, ProjectFacts, Truth, UnitId};
use forge_packs::ids::EcosystemId;
use forge_packs::model::ecosystem::{Ecosystem, EnvEntry};
use forge_packs::model::environment::{AskInputs, Otherwise, Way, is_pattern};
use forge_sdk::ecosystem::{ProbeInput, Probed};
use forge_sdk::files::FileView;
use forge_sdk::tools::NoTools;
use forge_sdk::{Ports, Registry};
use forge_tools::unit::EnvironmentRecord;
use forge_tools::versions::{Identity, VersionCache};

/// How long a manager may take to say where its environment is.
const ASK_LIMIT: Duration = Duration::from_secs(20);

/// Each unit's environments.
pub(crate) type Found = BTreeMap<UnitId, Vec<EnvironmentRecord>>;

/// What finding environments reads.
pub(crate) struct Finder<'a, 'c> {
    pub(crate) facts: &'a ProjectFacts<'c>,
    pub(crate) judge: &'a Judge<'a, 'c>,
    pub(crate) world: &'a World,
    pub(crate) registry: &'a Registry,
    pub(crate) kept: &'a VersionCache,
    pub(crate) root: &'a Path,
    /// What the lookups read.
    pub(crate) read: RefCell<Read>,
}

/// What finding environments read (09.115): a change to one of these paths, or to one of these variables, can
/// change what is found; nothing else can, but a manager's answer kept by its own inputs (03.68).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Read {
    /// The directories listed or looked in, the environments tried and their package directories.
    pub(crate) paths: BTreeSet<PathBuf>,
    /// The variables read.
    pub(crate) vars: BTreeSet<String>,
}

impl Finder<'_, '_> {
    /// Each unit's environments, one per ecosystem: its own, else the nearest unit's above it (06.17); and the
    /// units where an ecosystem they use has none (03.70).
    pub(crate) fn all(&self) -> (Found, Vec<(UnitId, EcosystemId)>) {
        let units = self.facts.units();
        let mut own: BTreeMap<UnitId, BTreeMap<EcosystemId, EnvironmentRecord>> = BTreeMap::new();
        let mut missing = Vec::new();
        for unit in units.all() {
            let mut found = BTreeMap::new();
            for eco in self.ecosystems() {
                match self.find(unit.id(), eco) {
                    Some(Some(r)) => {
                        found.insert(eco.id.clone(), r);
                    }
                    Some(None) => missing.push((unit.id(), eco.id.clone())),
                    None => {}
                }
            }
            own.insert(unit.id(), found);
        }
        let mut out = BTreeMap::new();
        for unit in units.all() {
            let mut records: BTreeMap<EcosystemId, EnvironmentRecord> = BTreeMap::new();
            for id in std::iter::successors(Some(unit.id()), |id| units.parent(*id)) {
                for (eco, r) in own.get(&id).into_iter().flatten() {
                    records.entry(eco.clone()).or_insert_with(|| r.clone());
                }
            }
            out.insert(unit.id(), records.into_values().collect());
        }
        // a unit that has none of its own but one above it is no unit without one
        missing.retain(|(u, eco)| {
            out.get(u).is_none_or(|rs: &Vec<EnvironmentRecord>| rs.iter().all(|r| r.ecosystem != eco.as_str()))
        });
        (out, missing)
    }

    fn ecosystems(&self) -> impl Iterator<Item = &Ecosystem> {
        self.facts.catalog().ecosystems().ecosystems.values().filter(|e| e.environment.is_some())
    }

    /// The unit's own environment of `eco` (03.66): `None` where the unit has none of the ecosystem's packages and
    /// no manager of it; `Some(None)` where nothing is found.
    fn find(&self, unit: UnitId, eco: &Ecosystem) -> Option<Option<EnvironmentRecord>> {
        let env = eco.environment.as_ref()?;
        let manager = self.manager(unit, eco);
        if manager.is_none() && self.facts.deps(unit).of(&eco.id).is_none() {
            return None;
        }
        Some(self.found(unit, eco, env, manager.as_deref()))
    }

    fn found(
        &self,
        unit: UnitId,
        eco: &Ecosystem,
        env: &forge_packs::model::environment::Environment,
        manager: Option<&str>,
    ) -> Option<EnvironmentRecord> {
        let entry = manager.and_then(|m| self.entry(unit, eco, m));
        let own = entry.map(|e| &e.find).filter(|f| !f.is_empty());
        // a manager's answer is its environment; the ecosystem's own lookup, where it says so, only one the unit's
        // project or a package it declares is installed in
        let checked = |p: &Path| !env.holds_project || self.holds_project(unit, eco, p);
        let (mut found, mut by) = match own {
            Some(ways) => self.first(unit, ways, |_| true),
            None => self.first(unit, &env.find, checked),
        };
        if found.is_none() && own.is_some() && entry.is_some_and(|e| e.otherwise == Otherwise::Default) {
            (found, by) = self.first(unit, &env.find, checked);
        }
        let launch = entry.and_then(|e| e.launch.clone());
        if found.is_none() && launch.is_none() {
            return None;
        }
        let probed = found.as_deref().and_then(|p| self.probe(eco, p));
        // a directory the probe could not ask is still the root, without values; a file (an interpreter) is not
        if probed.is_none() && found.as_deref().is_some_and(|p| !p.is_dir()) {
            return None;
        }
        let root = probed.as_ref().map(|p| p.root.clone()).or(found);
        let bin = root.as_ref().map(|r| r.join(&env.bin)).filter(|b| b.is_dir());
        Some(EnvironmentRecord {
            ecosystem: eco.id.to_string(),
            inside: root.as_ref().is_some_and(|r| r.starts_with(self.root)),
            root,
            bin,
            launch,
            runtime: entry.and_then(|e| e.runtime.clone()),
            values: probed.map(|p| p.values).unwrap_or_default(),
            found_by: if by.is_empty() { "its manager's launch".to_owned() } else { by },
        })
    }

    /// The unit's value of the ecosystem's manager fact; `None` for its `otherwise` (no manager).
    fn manager(&self, unit: UnitId, eco: &Ecosystem) -> Option<String> {
        let fact = eco.manager.as_ref()?;
        let otherwise = self.facts.catalog().ecosystems().facts.get(fact).map(|f| f.otherwise.as_str());
        match self.facts.repo_fact(fact, unit) {
            FactValue::Known { value, .. } if Some(value.as_str()) != otherwise => Some(value),
            _ => None,
        }
    }

    /// The first entry of the manager whose `when` holds in the unit or a unit above it.
    fn entry(&self, unit: UnitId, eco: &Ecosystem, manager: &str) -> Option<&EnvEntry> {
        let units = self.facts.units();
        self.facts.catalog().ecosystems().environments.iter().find(|e| {
            e.ecosystem == eco.id
                && e.manager == manager
                && std::iter::successors(Some(unit), |id| units.parent(*id))
                    .any(|id| self.judge.eval(&e.when, id).truth == Truth::True)
        })
    }

    /// The first path a way finds that `takes`, with how it was found (03.67).
    fn first(&self, unit: UnitId, ways: &[Way], takes: impl Fn(&Path) -> bool) -> (Option<PathBuf>, String) {
        ways.iter()
            .flat_map(|w| self.way(unit, w))
            .find(|(p, _)| takes(p))
            .map_or((None, String::new()), |(p, by)| (Some(p), by))
    }

    /// Whether the unit's project, or a package it declares, is installed in the environment at `path`: one of
    /// its package directories' distributions was installed from the unit's directory or one above it, or is one
    /// the unit declares (03.67 `holds_project`).
    fn holds_project(&self, unit: UnitId, eco: &Ecosystem, path: &Path) -> bool {
        let Some(code) = eco.modules.as_ref().and_then(|c| self.registry.get(c).ok()) else {
            return false;
        };
        let Some(probed) = self.probe(eco, path) else {
            return false;
        };
        let packages: Vec<&String> = probed.values.get("packages").into_iter().flatten().collect();
        self.read.borrow_mut().paths.extend(packages.iter().map(PathBuf::from));
        let dirs: Vec<FileView> = packages.into_iter().map(FileView::new).collect();
        let held = (code.holding)(&dirs);
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let dir = real(&self.root.join(self.facts.units().get(unit).dir()));
        if held.folders.iter().any(|f| dir.starts_with(real(f))) {
            return true;
        }
        let declared = self.facts.deps(unit).of(&eco.id);
        held.names.iter().any(|n| declared.is_some_and(|d| d.contains_key(&self.facts.normalise(&eco.id, n))))
    }

    /// The paths a way finds, in order, with how each was found.
    fn way(&self, unit: UnitId, way: &Way) -> Vec<(PathBuf, String)> {
        let found = self.way_read(unit, way);
        let mut read = self.read.borrow_mut();
        match way {
            Way::Var { name } => {
                read.vars.insert(name.clone());
            }
            _ => read.paths.extend(self.up(unit)),
        }
        read.paths.extend(found.iter().map(|(p, _)| p.clone()));
        found
    }

    fn way_read(&self, unit: UnitId, way: &Way) -> Vec<(PathBuf, String)> {
        let holding = |p: &Path, holds: &Option<String>| p.is_dir() && holds.as_ref().is_none_or(|h| holds_entry(p, h));
        match way {
            Way::Dir { path, holds } if is_pattern(path) => {
                // a folder is known by what it holds, whatever its name: hidden ones (`.venv`) too
                let Ok(glob) = Glob::new(path, Dialect { hidden: Hidden::Matched }) else { return Vec::new() };
                self.up(unit)
                    .into_iter()
                    .flat_map(|d| {
                        let mut names: Vec<String> = std::fs::read_dir(&d)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .filter_map(|e| e.file_name().into_string().ok())
                            .filter(|n| glob.is_match(n))
                            .collect();
                        names.sort();
                        names.into_iter().map(move |n| (d.join(&n), n))
                    })
                    .filter(|(p, _)| holding(p, holds))
                    .collect()
            }
            _ => self.one(unit, way).into_iter().collect(),
        }
    }

    fn one(&self, unit: UnitId, way: &Way) -> Option<(PathBuf, String)> {
        let env = &self.world.env;
        match way {
            Way::Var { name } => {
                let value = env.get(name).filter(|v| !v.is_empty())?;
                let path = Path::new(value);
                let found = if path.is_absolute() {
                    Some(path.to_path_buf()).filter(|p| p.is_dir())
                } else {
                    self.up(unit).into_iter().map(|d| d.join(path)).find(|p| p.is_dir())
                };
                found.map(|p| (p, name.clone()))
            }
            Way::Dir { path, holds } => self
                .up(unit)
                .into_iter()
                .map(|d| d.join(path))
                .find(|p| p.is_dir() && holds.as_ref().is_none_or(|h| holds_entry(p, h)))
                .map(|p| (p, path.clone())),
            Way::File { path } => self.up(unit).into_iter().find_map(|d| {
                let text = std::fs::read_to_string(d.join(path)).ok()?;
                let line = text.lines().next()?.trim();
                let found = d.join(line);
                found.exists().then(|| (found, path.clone()))
            }),
            Way::Ask { run, inputs } => self.ask(unit, run, inputs).map(|p| (p, run.join(" "))),
        }
    }

    /// The unit's directory, then each directory above it up to the repository root.
    fn up(&self, unit: UnitId) -> Vec<PathBuf> {
        let dir = self.root.join(self.facts.units().get(unit).dir());
        dir.ancestors().take_while(|d| d.starts_with(self.root)).map(Path::to_path_buf).collect()
    }

    /// A manager's answer: kept while its inputs are unchanged and the path it gave exists (03.68); a failure is
    /// never kept, so a manager that has not made its environment yet is asked again.
    fn ask(&self, unit: UnitId, run: &[String], inputs: &AskInputs) -> Option<PathBuf> {
        let dir = self.root.join(self.facts.units().get(unit).dir());
        let key = format!("ask|{}|{}|{}", dir.display(), run.join(" "), self.inputs(unit, inputs));
        if let Some(kept) = self.kept.answer(&key).map(PathBuf::from).filter(|p| p.exists()) {
            return Some(kept);
        }
        let (program, args) = run.split_first()?;
        let inv = Invocation::new(program).args(args).cwd(&dir).timeout(ASK_LIMIT);
        let out = self.world.proc.run(&inv).ok().filter(|o| o.status.success())?;
        let line = out.stdout_text().lines().map(str::trim).find(|l| !l.is_empty())?.to_owned();
        let path = dir.join(&line);
        if !path.exists() {
            return None;
        }
        self.kept.keep(&key, &path.to_string_lossy());
        Some(path)
    }

    /// The identities of an `ask`'s inputs, as one key part.
    fn inputs(&self, unit: UnitId, inputs: &AskInputs) -> String {
        let id =
            |p: &Path| std::fs::metadata(p).map_or_else(|_| "-".to_owned(), |m| format!("{}:{}", m.size(), m.mtime()));
        let mut parts = Vec::new();
        for f in &inputs.files {
            for d in self.up(unit) {
                parts.push(format!("{}={}", d.join(f).display(), id(&d.join(f))));
            }
        }
        for m in &inputs.machine {
            let p = self.machine_path(m);
            parts.push(format!("{}={}", p.display(), id(&p)));
        }
        let env = &self.world.env;
        for v in &inputs.vars {
            match v.strip_suffix('*') {
                Some(prefix) => {
                    let mut set: Vec<String> = env
                        .vars()
                        .filter_map(|(k, val)| {
                            let k = k.to_str()?;
                            k.starts_with(prefix).then(|| format!("{k}={}", val.to_string_lossy()))
                        })
                        .collect();
                    set.sort();
                    parts.extend(set);
                }
                None => parts.push(format!("{v}={}", env.get(v).unwrap_or(""))),
            }
        }
        parts.join(",")
    }

    /// A `machine` input's path: `~` the home directory, `{config_dir}` the per-user configuration directory.
    fn machine_path(&self, written: &str) -> PathBuf {
        let env = &self.world.env;
        let home = env.home_dir().unwrap_or_default();
        let config = if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else {
            env.xdg_config_home().unwrap_or_else(|| home.join(".config"))
        };
        let filled = written.replace("{config_dir}", &config.to_string_lossy());
        match filled.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(filled),
        }
    }

    /// The ecosystem's probe of `path`, kept by the path's identity (03.69); without a probe, the path itself.
    fn probe(&self, eco: &Ecosystem, path: &Path) -> Option<Probed> {
        let Some(code) = eco.probe.as_ref() else {
            let root = if path.is_dir() { path.to_path_buf() } else { path.parent()?.to_path_buf() };
            return Some(Probed { root, values: BTreeMap::new() });
        };
        let key = Identity::of(path).map(|i| format!("probe|{}|{i:?}", eco.id));
        if let Some(kept) = key.as_ref().and_then(|k| self.kept.answer(k))
            && let Ok(p) = serde_json::from_str::<Probed>(&kept)
            && p.root.exists()
        {
            return Some(p);
        }
        let probe = self.registry.get(code).ok()?;
        let probed = probe(&ProbeInput { path }, &Ports::of(self.world, &NoTools))?;
        if let (Some(k), Ok(json)) = (key, serde_json::to_string(&probed)) {
            self.kept.keep(&k, &json);
        }
        Some(probed)
    }
}

/// Whether `dir` holds the entry `holds` names (03.67): that file or folder, or for a pattern any entry it matches,
/// a hidden one only where the pattern writes the `.`.
fn holds_entry(dir: &Path, holds: &str) -> bool {
    if !is_pattern(holds) {
        return dir.join(holds).exists();
    }
    let Ok(glob) = Glob::new(holds, Dialect::FILES) else { return false };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_str().is_some_and(|n| glob.is_match(n)))
}

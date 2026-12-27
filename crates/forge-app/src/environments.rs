//! Each unit's environment of each ecosystem, found the way its package manager finds it (spec 03.66–03.70): the
//! `environment` of the unit's manager (or the ecosystem's own lookup) tries its ways in order; the path found goes
//! through the ecosystem's probe. Found once per command for every unit, then read by every consumer through
//! [`FactsUnits`] (tool resolution, servers, base copies, installed versions, `forge status`).
//!
//! [`FactsUnits`]: crate::wiring::FactsUnits

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use forge_core::glob::{Glob, expand};
use forge_core::ids::ToolId;
use forge_core::relpath::{named, upward};
use forge_core::template::Template;
use forge_core::world::World;
use forge_project::PackHost;
use forge_project::model::ports::EcosystemCode;
use forge_project::model::{FactValue, Judge, ProjectFacts, Truth, UnitId};
use forge_project::packs::CodeRef;
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::ecosystem::{Ecosystem, EnvEntry};
use forge_project::packs::model::environment::{AskWay, DirWay, Environment, KeptBy, MachineHole, PathInWay, Way};
use forge_sdk::ecosystem::{Holding, Installed, Probed};
use forge_sdk::files::FileView;
use forge_sdk::kind;
use forge_tools::ToolTable;
use forge_tools::unit::EnvironmentRecord;
use forge_tools::versions::Identity;

/// How long a manager may take to say where its environment is (06.165).
const ASK_LIMIT: Duration = Duration::from_secs(20);

/// The ways of a manager that gives none, or of a unit without one: the ecosystem's own lookup.
const OWN_LOOKUP: &[Way] = &[Way::Default];

/// Each unit's environments.
pub(crate) type Found = BTreeMap<UnitId, Vec<EnvironmentRecord>>;

/// What finding environments reads.
pub(crate) struct Finder<'a, 'c> {
    pub(crate) facts: &'a ProjectFacts<'c>,
    pub(crate) judge: &'a Judge<'a, 'c>,
    pub(crate) world: &'a World,
    pub(crate) host: &'a PackHost<'a>,
    /// What the environments tried hold.
    pub(crate) holdings: &'a Holdings<'a>,
    /// The Project's tool table: its runner asks the managers, its cache keeps their answers.
    pub(crate) tools: &'a ToolTable<'a>,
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

/// An ecosystem, and the package directories of one of its environments.
type PackageDirs = (EcosystemId, Vec<String>);

/// What the environments of a command hold (03.67), each read once, when first asked.
#[derive(Debug)]
pub(crate) struct Holdings<'a> {
    host: &'a PackHost<'a>,
    kept: Mutex<BTreeMap<PackageDirs, Arc<Holding>>>,
}

impl<'a> Holdings<'a> {
    pub(crate) fn new(host: &'a PackHost<'a>) -> Holdings<'a> {
        Holdings { host, kept: Mutex::default() }
    }

    /// What the package directories `packages` of an environment of `eco` hold, as its `modules` code says.
    fn of(&self, eco: &Ecosystem, code: &CodeRef<kind::Modules>, packages: &[String]) -> Arc<Holding> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let read = || {
            let dirs: Vec<FileView> = packages.iter().map(FileView::new).collect();
            Arc::new(self.host.holding(code, &dirs))
        };
        kept.entry((eco.id.clone(), packages.to_vec())).or_insert_with(read).clone()
    }

    /// The package `name` of `eco`, compared as its `names` code says (03.27), in the environment `at`.
    pub(crate) fn package(&self, eco: &Ecosystem, at: &EnvironmentRecord, name: &str) -> Option<Installed> {
        let held = self.of(eco, eco.modules.as_ref()?, at.values.get("packages")?);
        let names = eco.notation.names.as_ref();
        let normal = |n: &str| names.map_or_else(|| n.to_owned(), |code| self.host.normalise(code, n));
        let wanted = normal(name);
        held.packages.iter().find(|p| normal(&p.name) == wanted).cloned()
    }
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
        env: &Environment,
        manager: Option<&str>,
    ) -> Option<EnvironmentRecord> {
        let entry = manager.and_then(|m| self.entry(unit, eco, m));
        let ways = entry.map(|e| e.find.as_slice()).filter(|f| !f.is_empty()).unwrap_or(OWN_LOOKUP);
        // what any way finds is an environment of the ecosystem; the ecosystem's own lookup finds only one the unit's
        // project or a package it declares is installed in, where the ecosystem's code says what one holds
        let is_one = |p: &Path| self.is_environment(eco, env, p);
        let checked = |p: &Path| is_one(p) && (eco.modules.is_none() || self.holds_project(unit, eco, p));
        let found = ways.iter().find_map(|way| match way {
            Way::Default => self.first(unit, env, &env.find, checked),
            way => self.first(unit, env, std::slice::from_ref(way), is_one),
        });
        let (found, by) = found.map_or((None, None), |(path, by)| (Some(path), Some(by)));
        let launch = entry.and_then(|e| e.launch.clone());
        if found.is_none() && launch.is_none() {
            return None;
        }
        let probed = found.as_deref().and_then(|p| self.probe(eco, p));
        // a directory no probe answers for is still the root, without values (03.69)
        let root = probed.as_ref().map(|p| p.root.clone()).or(found);
        let bin = root.as_ref().map(|r| r.join(&env.bin)).filter(|b| b.is_dir());
        Some(EnvironmentRecord {
            ecosystem: eco.id.to_string(),
            inside: root.as_ref().is_some_and(|r| r.starts_with(self.root)),
            root,
            bin,
            launch,
            runs_on: entry.and_then(|e| e.runs_on.clone()),
            values: probed.map(|p| p.values).unwrap_or_default(),
            found_by: by.unwrap_or_else(|| "its manager's launch".to_owned()),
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

    /// The manager's `environment`, where its `when` holds in the unit or a unit above it.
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
    fn first(
        &self,
        unit: UnitId,
        env: &Environment,
        ways: &[Way],
        takes: impl Fn(&Path) -> bool,
    ) -> Option<(PathBuf, String)> {
        ways.iter().flat_map(|w| self.way(unit, env, w)).find(|(p, _)| takes(p))
    }

    /// Whether `path` is an environment of the ecosystem (03.67): the folder itself, or the root an interpreter there
    /// says it is of (03.69), is marked as one.
    fn is_environment(&self, eco: &Ecosystem, env: &Environment, path: &Path) -> bool {
        if path.is_dir() {
            return marked(env, path);
        }
        self.probe(eco, path).is_some_and(|p| marked(env, &p.root))
    }

    /// Whether the unit's project, or a package it declares, is installed in the environment at `path`: one of
    /// its package directories' distributions was installed from the unit's directory or one above it, or is one
    /// the unit declares (03.67).
    fn holds_project(&self, unit: UnitId, eco: &Ecosystem, path: &Path) -> bool {
        let Some(code) = eco.modules.as_ref() else {
            return false;
        };
        let Some(probed) = self.probe(eco, path) else {
            return false;
        };
        let packages = probed.values.get("packages").map_or(&[][..], Vec::as_slice);
        self.read.borrow_mut().paths.extend(packages.iter().map(PathBuf::from));
        let held = self.holdings.of(eco, code, packages);
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let dir = real(&self.root.join(self.facts.units().get(unit).dir()));
        if held.folders.iter().any(|f| dir.starts_with(real(f))) {
            return true;
        }
        held.packages.iter().any(|p| self.facts.depends_on(unit, &eco.id, &p.name))
    }

    /// The paths a way finds, in order, with how each was found.
    fn way(&self, unit: UnitId, env: &Environment, way: &Way) -> Vec<(PathBuf, String)> {
        let found = self.way_read(unit, env, way);
        let mut read = self.read.borrow_mut();
        match way {
            Way::Var(var) => {
                read.vars.insert(var.name().to_owned());
            }
            _ => read.paths.extend(self.up(unit)),
        }
        read.paths.extend(found.iter().map(|(p, _)| p.clone()));
        found
    }

    fn way_read(&self, unit: UnitId, env: &Environment, way: &Way) -> Vec<(PathBuf, String)> {
        match way {
            Way::Dir(DirWay { dir }) if !dir.is_literal() => {
                // a folder is known by what it holds, whatever its name: hidden ones (`.venv`) too; the others are not
                // looked at again
                let named = |p: PathBuf| {
                    let name = p.file_name()?.to_string_lossy().into_owned();
                    Some((p, name))
                };
                self.up(unit)
                    .into_iter()
                    .flat_map(|d| expand(&d, dir.as_str()).into_iter().filter_map(named))
                    .filter(|(p, _)| p.is_dir() && marked(env, p))
                    .collect()
            }
            _ => self.one(unit, env, way).into_iter().collect(),
        }
    }

    fn one(&self, unit: UnitId, of: &Environment, way: &Way) -> Option<(PathBuf, String)> {
        let env = &self.world.env;
        match way {
            Way::Default => None,
            Way::Var(var) => {
                let value = env.get(var.name()).filter(|v| !v.is_empty())?;
                let path = Path::new(value);
                let found = if path.is_absolute() {
                    Some(path.to_path_buf()).filter(|p| p.is_dir())
                } else {
                    self.up(unit).into_iter().map(|d| d.join(path)).find(|p| p.is_dir())
                };
                found.map(|p| (p, var.name().to_owned()))
            }
            // the nearest that is an environment: another folder of that name does not hide one above it
            Way::Dir(DirWay { dir }) => upward(self.facts.units().get(unit).dir(), &[dir.as_str()])
                .map(|(_, _, p)| self.root.join(p))
                .find(|p| p.is_dir() && marked(of, p))
                .map(|p| (p, dir.to_string())),
            Way::PathIn(PathInWay { path_in }) => {
                upward(self.facts.units().get(unit).dir(), &[path_in]).find_map(|(d, _, file)| {
                    let text = std::fs::read_to_string(self.root.join(file)).ok()?;
                    let found = self.root.join(d).join(text.lines().next()?.trim());
                    found.exists().then(|| (found, path_in.clone()))
                })
            }
            Way::Ask(way) => self.ask(unit, way).map(|p| (p, way.ask.join(" "))),
        }
    }

    /// The unit's directory, then each directory above it up to the repository root.
    fn up(&self, unit: UnitId) -> Vec<PathBuf> {
        let dir = self.root.join(self.facts.units().get(unit).dir());
        dir.ancestors().take_while(|d| d.starts_with(self.root)).map(Path::to_path_buf).collect()
    }

    /// A manager's answer: kept while what it is `kept_by` is unchanged and the path it gave exists (03.68); a
    /// failure is never kept, so a manager that has not made its environment yet is asked again.
    fn ask(&self, unit: UnitId, AskWay { ask: run, kept_by }: &AskWay) -> Option<PathBuf> {
        let dir = self.root.join(self.facts.units().get(unit).dir());
        let key = format!("ask|{}|{}|{}", dir.display(), run.join(" "), self.identities(unit, kept_by));
        if let Some(kept) = self.tools.versions().answer(&key).map(PathBuf::from).filter(|p| p.exists()) {
            return Some(kept);
        }
        let tool = ToolId::parse(run.first()?).ok()?;
        let runner = self.tools.runner();
        let inv = match self.tools.catalog().tool(&tool) {
            Some(spec) => runner.invocation(spec, run),
            None => runner.plain(run),
        };
        let out = runner.run(&tool, &inv.cwd(&dir).timeout(ASK_LIMIT)).ok().filter(|o| o.status.success())?;
        // several lines are no answer: they do not say which is the environment
        let mut lines = out.stdout.lines().map(str::trim).filter(|l| !l.is_empty());
        let (Some(line), None) = (lines.next(), lines.next()) else { return None };
        let path = dir.join(line);
        if !path.exists() {
            return None;
        }
        self.tools.versions().keep(&key, &path.to_string_lossy());
        Some(path)
    }

    /// The identities of what an answer is kept by, as one key part.
    fn identities(&self, unit: UnitId, kept_by: &[KeptBy]) -> String {
        let mut parts = Vec::new();
        let env = &self.world.env;
        for kept in kept_by {
            match kept {
                KeptBy::File(f) => parts.extend(self.up(unit).iter().map(|d| Identity::part(&d.join(f)))),
                KeptBy::Machine(m) => parts.extend(self.machine_path(m).map(|p| Identity::part(&p))),
                KeptBy::Var(v) => parts.push(format!("{}={}", v.name(), env.get(v.name()).unwrap_or(""))),
                KeptBy::Vars(prefix) => {
                    let mut set: Vec<String> = env
                        .vars()
                        .filter_map(|(k, val)| {
                            let k = k.to_str()?;
                            k.starts_with(prefix.name()).then(|| format!("{k}={}", val.to_string_lossy()))
                        })
                        .collect();
                    set.sort();
                    parts.extend(set);
                }
            }
        }
        parts.join(",")
    }

    /// The path of a file of the machine: `~` the home directory, `{config_dir}` the per-user configuration
    /// directory; `None` where this machine has none.
    fn machine_path(&self, written: &Template<MachineHole>) -> Option<PathBuf> {
        let env = &self.world.env;
        let config = env.user_config_dir();
        let config = config.as_ref().map(|c| c.to_string_lossy());
        let filled = written.try_fill(|MachineHole::ConfigDir| config.clone().ok_or(())).ok()?;
        Some(named(&filled, self.root, env.home_dir().as_deref()))
    }

    /// What the ecosystem's probe says of `path`, kept by the path's identity (03.69); `None` without a probe, or when
    /// it answers nothing.
    fn probe(&self, eco: &Ecosystem, path: &Path) -> Option<Probed> {
        let code = eco.probe.as_ref()?;
        let key = Identity::of(path).map(|i| format!("probe|{}|{i:?}", eco.id));
        if let Some(kept) = key.as_ref().and_then(|k| self.tools.versions().answer(k))
            && let Ok(p) = serde_json::from_str::<Probed>(&kept)
            && p.root.exists()
        {
            return Some(p);
        }
        let probed = self.host.probe(code, path)?;
        if let (Some(k), Ok(json)) = (key, serde_json::to_string(&probed)) {
            self.tools.versions().keep(&k, &json);
        }
        Some(probed)
    }
}

/// Whether the folder `dir` holds what makes one an environment (03.67).
fn marked(env: &Environment, dir: &Path) -> bool {
    env.holds.is_empty() || env.holds.iter().any(|h| holds_entry(dir, h))
}

/// Whether `dir` holds the entry `holds` names (03.67): that file or folder, or for a pattern any entry it matches,
/// a hidden one only where the pattern writes the `.`.
fn holds_entry(dir: &Path, holds: &Glob) -> bool {
    if holds.is_literal() {
        return dir.join(holds.as_str()).exists();
    }
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_str().is_some_and(|n| holds.is_match(n)))
}

//! Project facts (spec 03): what Forge reads from the repository to decide what applies where — files, units,
//! dependencies, roles, libraries, publishing evidence and facts — gathered once per command from the ports the
//! caller gives. Machine facts are not read here: they are [`FactValue::Unknown`] at plan time and judged by a
//! run-time [`Judge`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use forge_packs::ids::{EcosystemId, FactName, RoleName, SourceName};
use forge_packs::issues::FileRef;
use forge_packs::model::condition::EvalTime;
use forge_packs::model::support::RoleMarker;
use forge_packs::{Catalog, ProjectConfig};

use crate::deps::{DepReader, FactNote, UnitDeps};
use crate::error::FactsError;
use crate::eval::{Judge, Moment, PlanState, Truth, Verdict};
use forge_core::relpath::within;

use crate::files::RepoFiles;
use crate::ports::{EcosystemCode, ReadFile};
use crate::roles::{RoleIndex, Roles};
use crate::units::{UnitId, Units};

/// Where a fact's value is true: the repository (the same on every machine, 03.33) or this machine (03.32, 03.34).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FactOrigin {
    /// A repo fact.
    Repository,
    /// A machine fact, as this machine has it.
    ThisMachine,
}

/// Why a fact has its value.
#[derive(Debug, Clone)]
pub enum FactCause<'c> {
    /// A signal held: the first by rank (03.30).
    Signal {
        /// Its rank.
        rank: u32,
        /// The `ecosystem.yaml` that declares it.
        file: FileRef,
        /// Its `when`'s verdict.
        verdict: Verdict<'c>,
        /// Whose value it is.
        origin: FactOrigin,
    },
    /// No signal held: the fact's `otherwise`.
    Otherwise {
        /// Whose value it is.
        origin: FactOrigin,
    },
}

impl FactCause<'_> {
    /// Whose value it is.
    pub fn origin(&self) -> FactOrigin {
        match self {
            FactCause::Signal { origin, .. } | FactCause::Otherwise { origin } => *origin,
        }
    }
}

/// A fact's value in a unit.
#[derive(Debug, Clone)]
pub enum FactValue<'c> {
    /// Known, with its cause.
    Known {
        /// The value.
        value: String,
        /// Why.
        cause: FactCause<'c>,
    },
    /// A machine fact judged at plan time (03.32).
    Unknown,
}

struct NoFiles;

impl ReadFile for NoFiles {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
}

/// The project facts of one repository (or the empty facts of the user level).
pub struct ProjectFacts<'c> {
    catalog: &'c Catalog,
    code: &'c dyn EcosystemCode,
    files: RepoFiles,
    roles: Roles,
    index: RoleIndex,
    units: Units,
    deps: Vec<UnitDeps>,
    published: BTreeSet<EcosystemId>,
    notes: Vec<FactNote>,
    libraries: Mutex<BTreeMap<UnitId, BTreeSet<EcosystemId>>>,
    judging_libraries: Mutex<BTreeSet<UnitId>>,
    facts: Mutex<BTreeMap<(FactName, UnitId), FactValue<'c>>>,
}

impl std::fmt::Debug for ProjectFacts<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectFacts").field("files", &self.files).field("units", &self.units).finish_non_exhaustive()
    }
}

impl<'c> ProjectFacts<'c> {
    /// Reads the facts of a repository whose files are `files` (03.14), against the catalog, with `forge.yaml`'s
    /// role changes (07.34) and the ecosystem code; what the files' memory kept stands while it holds (03.64,
    /// 03.65). Fails only on a strict manifest at the root that does not parse (03.28).
    pub fn gather(
        catalog: &'c Catalog,
        config: &ProjectConfig,
        code: &'c dyn EcosystemCode,
        mut files: RepoFiles,
    ) -> Result<ProjectFacts<'c>, FactsError> {
        let roles = Roles::compute(catalog, config, &files);
        // Vendored directories are found before units, so they are matched from the repository root (03.62).
        files.set_vendored(vendored_dirs(&roles, &files, &Units::root_only(&files)));
        let units = Units::discover(catalog.ecosystems(), &files)?;
        let index = RoleIndex::build(&roles, &files, &units);
        let mut reader =
            DepReader { eco: catalog.ecosystems(), files: &files, code, locks: BTreeMap::new(), notes: Vec::new() };
        let mut deps = Vec::new();
        for unit in units.all() {
            deps.push(reader.read(unit, units.get(unit.project_root()))?);
        }
        let notes = reader.notes;
        let published = published(catalog, &files);
        let facts = ProjectFacts {
            catalog,
            code,
            files,
            roles,
            index,
            units,
            deps,
            published,
            notes,
            libraries: Mutex::new(BTreeMap::new()),
            judging_libraries: Mutex::new(BTreeSet::new()),
            facts: Mutex::new(BTreeMap::new()),
        };
        // Every repo fact of every unit, now: they are the same for every reader of these facts.
        for fact in catalog.ecosystems().facts.values().filter(|f| f.time == EvalTime::Plan) {
            for unit in facts.units.all() {
                facts.repo_fact(&fact.name, unit.id());
            }
        }
        Ok(facts)
    }

    /// The facts of the user level (02.17): no repository, one unit with no file.
    pub fn user_level(catalog: &'c Catalog, code: &'c dyn EcosystemCode) -> ProjectFacts<'c> {
        let files = RepoFiles::new(Vec::new(), Box::new(NoFiles));
        let units = Units::root_only(&files);
        let roles = Roles::compute(catalog, &ProjectConfig::default(), &files);
        let index = RoleIndex::build(&roles, &files, &units);
        ProjectFacts {
            catalog,
            code,
            files,
            roles,
            index,
            units,
            deps: vec![UnitDeps::default()],
            published: BTreeSet::new(),
            notes: Vec::new(),
            libraries: Mutex::new(BTreeMap::new()),
            judging_libraries: Mutex::new(BTreeSet::new()),
            facts: Mutex::new(BTreeMap::new()),
        }
    }

    /// The catalog the facts were read against.
    pub fn catalog(&self) -> &'c Catalog {
        self.catalog
    }

    /// The repository's files.
    pub fn files(&self) -> &RepoFiles {
        &self.files
    }

    /// The effective file roles.
    pub fn roles(&self) -> &Roles {
        &self.roles
    }

    /// Whether the repository-relative `path` has `role` here: a repository file's roles are read from the index,
    /// any other path (one not listed yet, a directory's probe) is matched.
    pub fn has_role(&self, path: &str, role: &RoleName) -> bool {
        match self.at(path).and_then(|at| self.index.has(at, role)) {
            Some(has) => has,
            None => self.roles.get(role).is_some_and(|r| r.matches(&self.files, &self.units, path)),
        }
    }

    /// Whether `role` holds no file here.
    pub fn role_is_empty(&self, role: &RoleName) -> bool {
        self.index.members(role).is_empty()
    }

    /// The repository files of `role`, sorted.
    pub fn role_files(&self, role: &RoleName) -> impl Iterator<Item = &str> {
        self.index.members(role).iter().map(|at| self.files.paths()[*at].as_str())
    }

    /// The files of `role` in `unit` (the deepest unit holding each), relative to the unit's directory: the form
    /// pack code is given them in (spec 08 Formats, "Action request"); sorted.
    pub fn role_files_in(&self, role: &RoleName, unit: UnitId) -> impl Iterator<Item = &str> {
        let dir = self.units.get(unit).dir();
        self.role_files(role).filter(move |p| self.units.of_path(p) == unit).filter_map(move |p| within(dir, p))
    }

    /// The position of a repository file in [`RepoFiles::paths`].
    fn at(&self, path: &str) -> Option<usize> {
        self.files.paths().binary_search_by(|p| p.as_str().cmp(path)).ok()
    }

    /// The units.
    pub fn units(&self) -> &Units {
        &self.units
    }

    /// A unit's dependencies.
    pub fn deps(&self, unit: UnitId) -> &UnitDeps {
        &self.deps[unit.index()]
    }

    /// The ecosystems the repository shows evidence of publishing to (03.38).
    pub fn published(&self) -> &BTreeSet<EcosystemId> {
        &self.published
    }

    /// What was read and could not be used (an unparsable manifest outside the strict root, a lock its reader
    /// refused).
    pub fn notes(&self) -> &[FactNote] {
        &self.notes
    }

    /// A package name as its ecosystem compares it (03.27).
    pub fn normalise(&self, ecosystem: &EcosystemId, name: &str) -> String {
        crate::deps::normalise(self.catalog.ecosystems(), self.code, ecosystem, name)
    }

    /// The packages a manifest's text declares (03.24), as `<ecosystem>:<name>` normalised: every dependency source
    /// whose files name `path` (relative to its unit) read from `text`; none when no source reads it or it does not
    /// parse.
    pub fn declared_in(&self, path: &str, text: &str) -> BTreeSet<(EcosystemId, String)> {
        let eco = self.catalog.ecosystems();
        eco.dependencies
            .iter()
            .filter(|source| crate::deps::reads_file(source, path))
            .filter_map(|source| Some((source, source.format.parse(text).ok()?)))
            .flat_map(|(source, value)| {
                let (found, _) = crate::deps::declarations(eco, self.code, source, &value);
                found.into_iter().map(move |d| (source.ecosystem.clone(), d.name))
            })
            .collect()
    }

    /// The ecosystem of the named dependency source.
    pub(crate) fn source_ecosystem(&self, source: &SourceName) -> Option<&EcosystemId> {
        let sources = &self.catalog.ecosystems().dependencies;
        sources.iter().find(|s| s.name.as_ref() == Some(source)).map(|s| &s.ecosystem)
    }

    /// Whether the unit depends on `package` in the ecosystem named `ecosystem` (an unknown ecosystem: no).
    pub fn depends_on(&self, unit: UnitId, ecosystem: &str, package: &str) -> bool {
        EcosystemId::parse(ecosystem)
            .is_ok_and(|id| self.deps(unit).of(&id).is_some_and(|d| d.contains_key(&self.normalise(&id, package))))
    }

    /// A judge of conditions over these facts, at `moment`, with the plan state `state`.
    pub fn judge<'a>(&'a self, moment: Moment<'a>, state: &'a PlanState) -> Judge<'a, 'c> {
        Judge::new(self, moment, state)
    }

    /// Whether the unit publishes a library to the ecosystem (03.37). A library entry's `when` naming `library`
    /// in the unit it is judging reads it as not yet known: false.
    pub fn library(&self, unit: UnitId, ecosystem: &EcosystemId) -> bool {
        if let Some(set) = self.libraries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&unit) {
            return set.contains(ecosystem);
        }
        if !self.judging_libraries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(unit) {
            return false;
        }
        let judge = Judge::bare(self, Moment::Plan);
        let set: BTreeSet<EcosystemId> = self
            .catalog
            .ecosystems()
            .libraries
            .iter()
            .filter(|l| judge.eval(&l.when, unit).truth == Truth::True)
            .map(|l| l.ecosystem.clone())
            .collect();
        let holds = set.contains(ecosystem);
        self.libraries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(unit, set);
        holds
    }

    /// A repo fact's value in a unit (the same at plan and run time, 03.33); a machine fact is
    /// [`FactValue::Unknown`] here.
    pub fn repo_fact(&self, fact: &FactName, unit: UnitId) -> FactValue<'c> {
        let key = (fact.clone(), unit);
        if let Some(v) = self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key) {
            return v.clone();
        }
        let machine = self.catalog.ecosystems().facts.get(fact).is_none_or(|f| f.time == EvalTime::Run);
        let value = if machine {
            FactValue::Unknown
        } else {
            // Signals name other facts acyclically (03.31): the recursion ends.
            Judge::bare(self, Moment::Plan).compute_fact(fact, unit, FactOrigin::Repository)
        };
        self.facts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key, value.clone());
        value
    }

    /// Every fact's value in a unit at plan time, by name (machine facts unknown).
    pub fn facts_of(&self, unit: UnitId) -> Vec<(&'c FactName, FactValue<'c>)> {
        self.catalog.ecosystems().facts.values().map(|f| (&f.name, self.repo_fact(&f.name, unit))).collect()
    }

    /// Whether the repository path is a file of a role carrying `marker` (03.51).
    pub fn is_marked(&self, marker: RoleMarker, path: &str) -> bool {
        match self.at(path) {
            Some(at) => self.index.is_marked(at, marker),
            None => self.roles.is_marked(&self.files, &self.units, marker, path),
        }
    }
}

/// The directories inside which a path is a file of a role marked `vendored` (03.15).
fn vendored_dirs(roles: &Roles, files: &RepoFiles, units: &Units) -> BTreeSet<String> {
    let mut dirs: BTreeSet<&str> = BTreeSet::new();
    for f in files.paths() {
        for (i, _) in f.match_indices('/') {
            dirs.insert(&f[..i]);
        }
    }
    let vendored: Vec<_> = roles.marked(RoleMarker::Vendored).collect();
    // A directory is judged by a probe path inside it; under a vendored directory every directory is.
    let mut out: BTreeSet<String> = BTreeSet::new();
    for d in dirs {
        if out.iter().any(|v| d.starts_with(v.as_str()) && d.as_bytes().get(v.len()) == Some(&b'/')) {
            continue;
        }
        let probe = format!("{d}/_");
        if vendored.iter().any(|r| r.matches(files, units, &probe)) {
            out.insert(d.to_owned());
        }
    }
    out
}

/// The ecosystems with publishing evidence (03.38): a CI file holding a matching line, or one of the files.
fn published(catalog: &Catalog, files: &RepoFiles) -> BTreeSet<EcosystemId> {
    let mut out = BTreeSet::new();
    for p in &catalog.ecosystems().publish {
        if p.files.iter().any(|f| files.contains(f)) {
            out.insert(p.ecosystem.clone());
            continue;
        }
        let mut ci = files.paths().iter().filter(|f| p.ci.entries().iter().any(|e| files.hits(&e.glob, "", f)));
        let found = ci.any(|f| matches!(files.first_line(f, &p.matches), crate::LineAnswer::At(_)));
        if found {
            out.insert(p.ecosystem.clone());
        }
    }
    out
}

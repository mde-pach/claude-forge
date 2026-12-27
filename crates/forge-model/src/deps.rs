//! A unit's dependencies (spec 03.22–03.28, 03.72, 03.77, 03.78): read from its dependency sources in rank order,
//! versions resolved from its project root's locks, both by the words of their `read`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use forge_core::keypath::Segments;
use forge_core::version::{DepVersion, VersionRange};
use forge_packs::ids::{EcosystemId, SourceName};
use forge_packs::model::code::{Allowed, CodeRef, kind};
use forge_packs::model::ecosystem::{DepSource, EcosystemIndex, Lock, Notation};
use forge_packs::model::reading::{PackageRead, ReadPackage, Reference, RootEntry};
use forge_packs::model::role_config::Step;
use serde_json::Value;

use crate::error::FactsError;
use forge_core::relpath::{join, name_of};

use crate::files::RepoFiles;
use crate::patterns::{self, By, PathPattern};
use crate::ports::EcosystemCode;
use crate::units::{Unit, UnitKind};
use forge_core::glob::{Glob, Polarity};

impl Dependency {
    /// Whether it is certainly in `range` (03.25): its locked or exact version is; a declared range is when every
    /// version it allows is; an unreadable version is in every range (03.26).
    pub fn within(&self, range: &VersionRange) -> bool {
        match &self.declared {
            Some(declared) => declared.within(range),
            None => self.version.satisfies(range),
        }
    }

    /// Its version as a reason names it: the declared range no lock resolves, else its version (03.25).
    pub fn shown(&self) -> String {
        self.declared.as_ref().map_or_else(|| self.version.to_string(), ToString::to_string)
    }

    /// Whether it may be in `range` (06.158): some version its declared range allows is, else as [`within`].
    ///
    /// [`within`]: Dependency::within
    pub fn may_be(&self, range: &VersionRange) -> bool {
        match &self.declared {
            Some(declared) => declared.allows_any(range),
            None => self.version.satisfies(range),
        }
    }
}

/// One dependency of a unit.
#[derive(Debug, Clone)]
pub struct Dependency {
    /// Its name, normalised by its ecosystem's `names` code.
    pub name: String,
    /// Its name as the manifest writes it.
    pub written: String,
    /// Its version.
    pub version: DepVersion,
    /// The range the manifest declares, while no lock resolves it (06.158).
    pub declared: Option<VersionRange>,
}

/// A unit's dependencies, by ecosystem and by named source.
#[derive(Debug, Clone, Default)]
pub struct UnitDeps {
    by_ecosystem: BTreeMap<EcosystemId, BTreeMap<String, Dependency>>,
    by_source: BTreeMap<SourceName, Vec<Dependency>>,
}

impl UnitDeps {
    /// The dependencies of one ecosystem, by normalised name.
    pub fn of(&self, ecosystem: &EcosystemId) -> Option<&BTreeMap<String, Dependency>> {
        self.by_ecosystem.get(ecosystem)
    }

    /// Every ecosystem's dependencies.
    pub fn all(&self) -> impl Iterator<Item = (&EcosystemId, &BTreeMap<String, Dependency>)> {
        self.by_ecosystem.iter()
    }

    /// What the named dependency source declares here, file by file, at their declared versions.
    pub fn of_source(&self, source: &SourceName) -> &[Dependency] {
        self.by_source.get(source).map_or(&[], Vec::as_slice)
    }
}

/// The versions a project root's locks resolve: by ecosystem, then normalised name; several where one lock holds the
/// package several times, in its order.
type Resolved = BTreeMap<EcosystemId, BTreeMap<String, Vec<DepVersion>>>;

/// The packages a unit's manifests declare, by ecosystem and normalised name (03.24).
type Declared = BTreeMap<(EcosystemId, String), Dependency>;

/// Reads dependencies for every unit.
pub(crate) struct DepReader<'a> {
    pub(crate) eco: &'a EcosystemIndex,
    pub(crate) files: &'a RepoFiles,
    pub(crate) code: &'a dyn EcosystemCode,
    /// What the locks of each project root read so far resolve, by its directory.
    pub(crate) roots: BTreeMap<String, Resolved>,
    /// The files of project roots that declarations referred to so far, by path; `None` for one that does not read.
    pub(crate) referred: RefCell<BTreeMap<String, Option<Value>>>,
}

impl DepReader<'_> {
    /// The unit's dependencies (03.24), versions resolved from `project_root`'s locks (03.23).
    pub(crate) fn read(&mut self, unit: &Unit, project_root: &Unit) -> Result<UnitDeps, FactsError> {
        let mut out = UnitDeps::default();
        let declared = self.declared(unit, project_root, &mut out.by_source)?;
        if !self.roots.contains_key(project_root.dir()) {
            self.roots.insert(project_root.dir().to_owned(), self.locked(project_root));
        }
        let locked = &self.roots[project_root.dir()];
        for (key, dep) in declared {
            let locked = locked.get(&key.0).and_then(|l| l.get(&key.1));
            let dep = resolved(dep, locked.map_or(&[], Vec::as_slice));
            out.by_ecosystem.entry(key.0).or_default().insert(key.1, dep);
        }
        Ok(out)
    }

    /// What the unit's manifests declare (03.24), and in `by_source`, what each named source does.
    fn declared(
        &self,
        unit: &Unit,
        project_root: &Unit,
        by_source: &mut BTreeMap<SourceName, Vec<Dependency>>,
    ) -> Result<Declared, FactsError> {
        let mut declared = Vec::new();
        for source in &self.eco.dependencies {
            let mut found = Vec::new();
            for doc in self.manifests(source, unit)? {
                let in_file = self.file_deps(source, &doc, project_root);
                if let Some(n) = &source.name {
                    by_source.entry(n.clone()).or_default().extend(in_file.values().cloned());
                }
                found.extend(in_file);
            }
            declared.push((source, found));
        }
        Ok(merged(declared))
    }

    /// A manifest's dependencies by name, the last declaration of a name whose version is read winning (03.24).
    fn file_deps(&self, source: &DepSource, doc: &Value, root: &Unit) -> BTreeMap<String, Dependency> {
        let dep =
            |d: Declaration| Dependency { name: d.name, written: d.written, declared: d.range, version: d.version };
        let mut out = BTreeMap::new();
        for d in declarations(self.code, source, doc, &|to, keys| self.referred(root, to, keys)) {
            if d.version != DepVersion::Unreadable || !out.contains_key(&d.name) {
                out.insert(d.name.clone(), dep(d));
            }
        }
        out
    }

    /// The first of `keys` that is in the file of `root` that `to` names (03.77).
    fn referred(&self, root: &Unit, to: &Reference, keys: &[Segments]) -> Option<Value> {
        let path = join(root.dir(), &to.file)?;
        let mut read = self.referred.borrow_mut();
        let doc = read.entry(path).or_insert_with_key(|path| self.files.parsed(path, to.format?)?.ok());
        keys.iter().find_map(|key| key.get(doc.as_ref()?)).cloned()
    }

    /// The parsed manifests of a source in a unit: its files without wildcards read from disk, its globs matched
    /// against the unit's files.
    fn manifests(&self, source: &DepSource, unit: &Unit) -> Result<Vec<Value>, FactsError> {
        let glob_hits = |glob: &Glob| -> Vec<String> {
            let pattern = PathPattern { polarity: Polarity::Include, by: By::Unit, glob: glob.clone() };
            let list = [pattern];
            self.files.asked_files(&list, Some(unit.dir()));
            let holds = |r: &&String| {
                unit.path_of(r).is_some_and(|p| patterns::holds(&list, self.files.vendored(), unit.dir(), &p))
            };
            unit.files().iter().filter(holds).cloned().collect()
        };
        let names: Vec<String> = (source.files.iter())
            .flat_map(|f| if f.is_literal() { vec![f.as_str().to_owned()] } else { glob_hits(f) })
            .collect();
        let mut out = Vec::new();
        for path in names.iter().filter_map(|name| unit.path_of(name)) {
            match self.files.parsed(&path, source.format) {
                Some(Ok(doc)) => out.push(doc),
                Some(Err(message)) if unit.kind() == UnitKind::Root && self.makes_a_package(&path) => {
                    return Err(FactsError::Manifest { file: path, message });
                }
                Some(Err(_)) | None => {}
            }
        }
        Ok(out)
    }

    /// Whether the manifest at `path` is of those that make a directory a package (`workspaces.packages`, 03.28).
    fn makes_a_package(&self, path: &str) -> bool {
        let name = name_of(path);
        self.eco.workspace_packages.iter().filter_map(|p| PathPattern::named(p)).any(|p| p.glob.is_match(name))
    }

    /// The versions the locks at a project root resolve, by ecosystem then normalised name: the first lock holding
    /// a package wins (03.25, 03.55).
    fn locked(&self, root: &Unit) -> Resolved {
        let (eco, code) = (self.eco, self.code);
        let mut out = Resolved::new();
        for root_lock in root_locks(eco, self.files, root.dir()).filter(RootLock::is_read) {
            let lock = root_lock.lock;
            if lock.read.is_empty() {
                continue;
            }
            let Some(Ok(doc)) = self.files.parsed(&root_lock.path, lock.format) else { continue };
            let notation = eco.ecosystems.get(&lock.ecosystem).map(|e| &e.notation);
            let mut held: BTreeMap<String, Vec<DepVersion>> = BTreeMap::new();
            for ReadPackage { written, .. } in packages(code, &lock.read, &doc, &|_, _| None) {
                // an entry without a version resolves none: a link to a folder of the project
                let Some(version) = written.version else { continue };
                let version = notation.map_or(DepVersion::Unreadable, |n| allowed(n, code, &version).version);
                held.entry(normalised(notation, code, &written.name)).or_default().push(version);
            }
            let map = out.entry(lock.ecosystem.clone()).or_default();
            for (name, versions) in held {
                map.entry(name).or_insert(versions);
            }
        }
        out
    }
}

/// A lock an ecosystem declares, at its place in a project root (03.23): the one lookup of a root's locks.
#[derive(Debug)]
pub struct RootLock<'c, 'f> {
    /// Its declaration.
    pub lock: &'c Lock,
    path: String,
    files: &'f RepoFiles,
}

impl RootLock<'_, '_> {
    /// Whether the project shares it: a repository file. A lock git ignores is not read (03.14: two clones would
    /// plan from different versions).
    fn is_read(&self) -> bool {
        self.files.contains(&self.path)
    }

    /// Whether git ignores it here, a file being there or not: no rule judges it (03.14, 04.72).
    pub fn is_ignored(&self) -> bool {
        !self.is_read() && self.files.ignores(&self.path)
    }
}

/// The locks of the project root at `root`, in the order they are read (03.55).
pub(crate) fn root_locks<'c, 'f>(
    eco: &'c EcosystemIndex,
    files: &'f RepoFiles,
    root: &str,
) -> impl Iterator<Item = RootLock<'c, 'f>> {
    eco.locks.iter().filter_map(move |lock| Some(RootLock { lock, path: join(root, &lock.file)?, files }))
}

/// A dependency at the version its project root's lock gives it, if one holds it (03.25): of several, the first its
/// declaration allows, else the first.
fn resolved(mut dep: Dependency, locked: &[DepVersion]) -> Dependency {
    let allowed = |v: &&DepVersion| match (&dep.declared, v) {
        (Some(range), DepVersion::Known(v)) => range.contains(v),
        (None, v) => **v == dep.version,
        (Some(_), DepVersion::Unreadable) => false,
    };
    if let Some(version) = locked.iter().find(allowed).or(locked.first()) {
        dep.version = version.clone();
        dep.declared = None;
    }
    dep
}

/// A package name as its ecosystem compares it (03.27): its `names` code applied.
pub fn normalise(eco: &EcosystemIndex, code: &dyn EcosystemCode, ecosystem: &EcosystemId, name: &str) -> String {
    normalised(eco.ecosystems.get(ecosystem).map(|e| &e.notation), code, name)
}

/// `name` as the `names` code of its ecosystem gives it; as it is without one.
fn normalised(notation: Option<&Notation>, code: &dyn EcosystemCode, name: &str) -> String {
    let names = notation.and_then(|n| n.names.as_ref());
    names.map_or_else(|| name.to_owned(), |names| code.normalise(names, name))
}

/// What a version or a range allows (03.25, 03.78), a manifest's or a lock's: as the ecosystem's `versions` code reads
/// it, else as npm reads it once the ecosystem's `ranges` rewrote it.
fn allowed(notation: &Notation, code: &dyn EcosystemCode, text: &str) -> Allowed {
    if let Some(versions) = &notation.versions {
        return code.read_version(versions, text);
    }
    let rewritten = Step::run(&notation.ranges, text.trim().to_owned()).into_iter().next().flatten();
    let range = rewritten.and_then(|r| VersionRange::parse(r.trim()).ok());
    Allowed { version: range.as_ref().and_then(VersionRange::lowest).into(), range }
}

/// The packages `doc`, a file parsed by its format, holds, by each entry of its `read` in turn (03.77); `root` gives
/// the entries of the project root they refer to.
fn packages(
    code: &dyn EcosystemCode,
    read: &[PackageRead<CodeRef<kind::Form>>],
    doc: &Value,
    root: RootEntry<'_>,
) -> Vec<ReadPackage> {
    read.iter().flat_map(|r| r.packages(doc, |form, value| code.read_form(form, value), root)).collect()
}

/// One dependency a dependency source reads from a manifest (03.24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The name, normalised by its ecosystem's `names` code.
    pub name: String,
    /// The name as the manifest writes it.
    pub written: String,
    /// The lowest version it allows (03.25).
    pub version: DepVersion,
    /// It is the language or the package manager: no registry has it, no lock resolves it.
    pub toolchain: bool,
    /// The range it declares, when it declares one (06.158).
    pub range: Option<VersionRange>,
    /// What the manifest writes of it: its requirement, its range, its table or its line.
    pub value: Value,
    /// Where it is declared: its keys and list indices, and the index of its line in a text of several.
    pub at: Segments,
}

/// Whether `path`, relative to its unit, is one of the source's manifests: a glob is matched against it, a name is its
/// file name's, at any depth. A manifest below the unit's root (an example's, a package no workspace names) declares
/// none of the unit's dependencies ([`DepReader`]), and what a change adds to it is judged all the same (04.72, 04.113).
pub fn reads_file(source: &DepSource, path: &str) -> bool {
    let name = name_of(path);
    source
        .files
        .iter()
        .any(|f| if f.is_literal() { f.as_str() == path || f.as_str() == name } else { f.is_match(path) })
}

/// What `text`, the content of the manifest `path` (relative to its unit), declares, by each of `sources` that
/// reads it, in rank order: every declaration, in reading order. A source whose format it does not parse as says
/// nothing of it; `None` when that leaves none. The text is read alone: what refers to an entry of the project root has
/// the name written here, and no version.
pub fn declarations_in<'e>(
    sources: &'e [DepSource],
    code: &dyn EcosystemCode,
    path: &str,
    text: &str,
) -> Option<Vec<(&'e DepSource, Vec<Declaration>)>> {
    let sources = sources.iter().filter(|s| reads_file(s, path));
    let read = |s: &'e DepSource| Some((s, declarations(code, s, &s.format.parse(text).ok()?, &|_, _| None)));
    let found: Vec<_> = sources.filter_map(read).collect();
    (!found.is_empty()).then_some(found)
}

/// Declarations as one unit has them (03.24): of a source the last of a name wins, across sources the first.
pub fn merged<'s, D>(
    by_source: impl IntoIterator<Item = (&'s DepSource, Vec<(String, D)>)>,
) -> BTreeMap<(EcosystemId, String), D> {
    let mut out = BTreeMap::new();
    for (source, declared) in by_source {
        for (name, d) in declared.into_iter().collect::<BTreeMap<_, _>>() {
            out.entry((source.ecosystem.clone(), name)).or_insert(d);
        }
    }
    out
}

/// What `doc`, a manifest of `source` parsed by its format, declares, in reading order (within a file the last of a
/// name wins, 03.24), each version read as the ecosystem writes it.
fn declarations(code: &dyn EcosystemCode, source: &DepSource, doc: &Value, root: RootEntry<'_>) -> Vec<Declaration> {
    let notation = &source.notation;
    let of = |read: &PackageRead<CodeRef<kind::Form>>| -> Vec<Declaration> {
        let one = |ReadPackage { written, value, at }| {
            let unread = Allowed { version: DepVersion::Unreadable, range: None };
            let Allowed { version, range } = written.version.map_or(unread, |v| allowed(notation, code, &v));
            let name = normalised(Some(notation), code, &written.name);
            Declaration { name, written: written.name, version, toolchain: read.toolchain, range, value, at }
        };
        packages(code, std::slice::from_ref(read), doc, root).into_iter().map(one).collect()
    };
    source.read.iter().flat_map(of).collect()
}

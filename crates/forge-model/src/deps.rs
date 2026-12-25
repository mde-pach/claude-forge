//! A unit's dependencies (spec 03.22–03.28, 03.72): read from its dependency sources in rank order through the
//! ecosystems' `form` code, versions resolved from its project root's locks through their `lock-reader` code.

use std::collections::BTreeMap;

use forge_core::keypath::Segments;
use forge_core::version::{DepVersion, VersionRange};
use forge_packs::ids::{EcosystemId, SourceName};
use forge_packs::model::code::{CodeRef, Declared, FormShape, Locked, kind};
use forge_packs::model::ecosystem::{DepRead, DepSource, EcosystemIndex, Lock};
use serde_json::Value;

use crate::error::FactsError;
use forge_core::relpath::join;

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
    /// The manifest that declares it (repository path).
    pub file: String,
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

/// The versions a project root's locks resolve: by ecosystem, then normalised name.
type Resolved = BTreeMap<EcosystemId, BTreeMap<String, DepVersion>>;

/// Reads dependencies for every unit.
pub(crate) struct DepReader<'a> {
    pub(crate) eco: &'a EcosystemIndex,
    pub(crate) files: &'a RepoFiles,
    pub(crate) code: &'a dyn EcosystemCode,
    pub(crate) locks: BTreeMap<String, Resolved>,
}

impl DepReader<'_> {
    /// The unit's dependencies (03.24), versions resolved from `project_root`'s locks (03.23).
    pub(crate) fn read(&mut self, unit: &Unit, project_root: &Unit) -> Result<UnitDeps, FactsError> {
        let mut out = UnitDeps::default();
        let mut declared = Vec::new();
        for source in &self.eco.dependencies {
            let mut found = Vec::new();
            for (file, value) in self.manifests(source, unit)? {
                let in_file = self.file_deps(source, &file, &value);
                if let Some(n) = &source.name {
                    out.by_source.entry(n.clone()).or_default().extend(in_file.values().cloned());
                }
                found.extend(in_file);
            }
            declared.push((source, found));
        }
        let locked = self.locked(project_root);
        for ((ecosystem, _), dep) in merged(declared) {
            let dep = resolved(dep, locked.get(&ecosystem));
            out.by_ecosystem.entry(ecosystem).or_default().insert(dep.name.clone(), dep);
        }
        Ok(out)
    }

    /// A manifest's dependencies by name, the last declaration of a name winning (03.24); the `form` code's errors
    /// are noted.
    fn file_deps(&self, source: &DepSource, file: &str, value: &Value) -> BTreeMap<String, Dependency> {
        let (entries, errors) = declarations(self.code, source, value);
        errors.into_iter().for_each(|message| self.files.not_read(file, message));
        let dep = |d: Declaration| Dependency {
            name: d.name,
            written: d.written,
            declared: d.range.clone(),
            version: d.version,
            file: file.to_owned(),
        };
        entries.into_iter().map(|d| (d.name.clone(), dep(d))).collect()
    }

    /// The parsed manifests of a source in a unit: its files without wildcards read from disk, its globs matched
    /// against the unit's files.
    fn manifests(&self, source: &DepSource, unit: &Unit) -> Result<Vec<(String, Value)>, FactsError> {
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
                Some(Ok(v)) => out.push((path, v)),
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
        let name = path.rsplit('/').next().unwrap_or(path);
        self.eco.workspace_packages.iter().filter_map(|p| PathPattern::named(p)).any(|p| p.glob.is_match(name))
    }

    /// The versions the locks at a project root resolve, by ecosystem then normalised name: the first lock holding
    /// a package wins (03.25, 03.55). Read once per project root.
    fn locked(&mut self, root: &Unit) -> Resolved {
        if let Some(l) = self.locks.get(root.dir()) {
            return l.clone();
        }
        let (eco, code) = (self.eco, self.code);
        let mut out = Resolved::new();
        for root_lock in root_locks(eco, self.files, root.dir()).filter(RootLock::is_read) {
            let lock = root_lock.lock;
            let Some(entries) = lock.reader.as_ref().and_then(|r| self.lock_entries(r, &root_lock.path)) else {
                continue;
            };
            let map = out.entry(lock.ecosystem.clone()).or_default();
            for e in entries {
                let name = normalise(eco, code, &lock.ecosystem, &e.name);
                map.entry(name).or_insert(e.version);
            }
        }
        self.locks.insert(root.dir().to_owned(), out.clone());
        out
    }

    /// The entries of the lock at `path`, the reader's error noted when it cannot be read.
    fn lock_entries(&self, reader: &CodeRef<kind::LockReader>, path: &str) -> Option<Vec<Locked>> {
        let text = self.files.text(path)?;
        let read = self.code.read_lock(reader, &text);
        read.map_err(|e| self.files.not_read(path, e.message)).ok()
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

/// A dependency with the version its project root's locks give it, if they hold it (03.25).
fn resolved(mut dep: Dependency, locked: Option<&BTreeMap<String, DepVersion>>) -> Dependency {
    if let Some(version) = locked.and_then(|m| m.get(&dep.name)) {
        dep.version = version.clone();
        dep.declared = None;
    }
    dep
}

/// A package name as its ecosystem compares it (03.27): its `names` code applied.
pub fn normalise(eco: &EcosystemIndex, code: &dyn EcosystemCode, ecosystem: &EcosystemId, name: &str) -> String {
    normalised(eco.ecosystems.get(ecosystem).and_then(|e| e.names.as_ref()), code, name)
}

/// `name` as the `names` code of its ecosystem gives it; as it is without one.
fn normalised(names: Option<&CodeRef<kind::Names>>, code: &dyn EcosystemCode, name: &str) -> String {
    names.map_or_else(|| name.to_owned(), |names| code.normalise(names, name))
}

/// Where a manifest declares something: a key, and the item of the list there.
type Place = (Segments, Option<usize>);

/// One dependency a dependency source reads from a manifest (03.24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The name, normalised by its ecosystem's `names` code.
    pub name: String,
    /// The name as the manifest writes it.
    pub written: String,
    /// The lowest version it allows (03.25).
    pub version: DepVersion,
    /// The shape of the entry it was read from (a `pin` names the package manager, which no lock resolves).
    pub shape: FormShape,
    /// The range it declares, when it declares one (06.158).
    pub range: Option<VersionRange>,
    /// What the manifest writes of it: its requirement, its range or its table.
    pub value: Value,
    /// The key it is declared at, and its place in the list there; `None` for a text.
    pub at: Option<Place>,
}

/// Whether `path`, relative to its unit, is one of the source's manifests: a glob is matched against it, a name is its
/// file name's, at any depth. A manifest below the unit's root (an example's, a package no workspace names) declares
/// none of the unit's dependencies ([`DepReader`]), and what a change adds to it is judged all the same (04.72, 04.113).
pub fn reads_file(source: &DepSource, path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    source
        .files
        .iter()
        .any(|f| if f.is_literal() { f.as_str() == path || f.as_str() == name } else { f.is_match(path) })
}

/// What `text`, the content of the manifest `path` (relative to its unit), declares, by each of `sources` that
/// reads it, in rank order: every declaration, in reading order. A source whose format it does not parse as says
/// nothing of it; `None` when that leaves none.
pub fn declarations_in<'e>(
    sources: &'e [DepSource],
    code: &dyn EcosystemCode,
    path: &str,
    text: &str,
) -> Option<Vec<(&'e DepSource, Vec<Declaration>)>> {
    let sources = sources.iter().filter(|s| reads_file(s, path));
    let read = |s: &'e DepSource| Some((s, declarations(code, s, &s.format.parse(text).ok()?).0));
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

/// What `value`, a manifest of `source` parsed by its format, declares, in reading order (within a file the last of
/// a name wins, 03.24): each `read` entry's key walked, its `form` code called, `skip` names left out, names
/// normalised. The second list holds the `form` code's errors.
fn declarations(code: &dyn EcosystemCode, source: &DepSource, value: &Value) -> (Vec<Declaration>, Vec<String>) {
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    for read in &source.read {
        for (at, input) in read_inputs(read, value) {
            match code.read_form(&read.form, &input) {
                Ok(entries) => out.extend(entries.into_iter().filter(|e| !read.skip.contains(&e.name)).map(
                    |Declared { name: written, version, range }| {
                        let entry = input.get(&written).filter(|_| read.shape == FormShape::Table);
                        Declaration {
                            name: normalised(source.names.as_ref(), code, &written),
                            version,
                            shape: read.shape,
                            range,
                            value: entry.or(input.get(0)).unwrap_or(&input).clone(),
                            at: at.clone().map(|(key, item)| match entry {
                                Some(_) => (key.child(&written), None),
                                None => (key, item),
                            }),
                            written,
                        }
                    },
                )),
                Err(e) => errors.push(e.message),
            }
        }
    }
    (out, errors)
}

/// What a `read` entry's `form` code reads in a manifest, each value with the key it is at: the whole of the manifest
/// for a text form or without a key, else what its key reaches (each value, for a wildcard key), a list item by item.
fn read_inputs(read: &DepRead, value: &Value) -> Vec<(Option<Place>, Value)> {
    let Some(path) = read.key.as_ref().filter(|_| read.shape != FormShape::Text) else {
        return vec![(None, value.clone())];
    };
    let reached = path.matches(value).into_iter().take(if path.is_wild() { usize::MAX } else { 1 });
    let found = reached.map(|m| (Segments::new(m.keys), m.value));
    let each = |(key, value): (Segments, Value)| match value {
        Value::Array(items) if read.shape == FormShape::List => {
            let item = |(i, v)| (Some((key.clone(), Some(i))), Value::Array(vec![v]));
            items.into_iter().enumerate().map(item).collect()
        }
        value => vec![(Some((key, None)), value)],
    };
    found.flat_map(each).collect()
}

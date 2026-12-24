//! A unit's dependencies (spec 03.22–03.29): read from its dependency sources in rank order through the
//! ecosystems' `form` code, versions resolved from its project root's locks through their `lock-reader` code.

use std::collections::{BTreeMap, BTreeSet};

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

/// Where a version came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionSource {
    /// A lock file (repository path).
    Lock(String),
    /// The declaration itself.
    Declaration,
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
    /// Where the version came from.
    pub resolved_by: VersionSource,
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

/// Something read that could not be used, said under the facts (never an error but at a strict root manifest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactNote {
    /// The repository path of the file.
    pub file: String,
    /// What went wrong.
    pub message: String,
}

/// The versions a project root's locks resolve: by ecosystem, then normalised name, the lock's path and version.
type Resolved = BTreeMap<EcosystemId, BTreeMap<String, (String, DepVersion)>>;

/// Reads dependencies for every unit.
pub(crate) struct DepReader<'a> {
    pub(crate) eco: &'a EcosystemIndex,
    pub(crate) files: &'a RepoFiles,
    pub(crate) code: &'a dyn EcosystemCode,
    pub(crate) locks: BTreeMap<String, Resolved>,
    pub(crate) notes: Vec<FactNote>,
}

impl DepReader<'_> {
    /// The unit's dependencies (03.24), versions resolved from `project_root`'s locks (03.23).
    pub(crate) fn read(&mut self, unit: &Unit, project_root: &Unit) -> Result<UnitDeps, FactsError> {
        let mut out = UnitDeps::default();
        // The declaration kept per ecosystem and name, with the index of its source.
        let mut declared: BTreeMap<(EcosystemId, String), (usize, Dependency)> = BTreeMap::new();
        for (index, source) in self.eco.dependencies.iter().enumerate() {
            for (file, value) in self.manifests(source, unit)? {
                let in_file = self.file_deps(source, file, &value);
                if let Some(n) = &source.name {
                    out.by_source.entry(n.clone()).or_default().extend(in_file.values().cloned());
                }
                for (name, dep) in in_file {
                    // Across sources the first stays, unless the later one replaces (03.24).
                    let key = (source.ecosystem.clone(), name);
                    if declared.get(&key).is_none_or(|(at, _)| *at == index || source.replaces) {
                        declared.insert(key, (index, dep));
                    }
                }
            }
        }
        let locked = self.locked(project_root);
        for ((ecosystem, _), (_, dep)) in declared {
            let dep = resolved(dep, locked.get(&ecosystem));
            out.by_ecosystem.entry(ecosystem).or_default().insert(dep.name.clone(), dep);
        }
        Ok(out)
    }

    /// A manifest's dependencies by name, the last declaration of a name winning (03.24); the `form` code's errors
    /// are noted.
    fn file_deps(&mut self, source: &DepSource, file: String, value: &Value) -> BTreeMap<String, Dependency> {
        let (entries, errors) = declarations(self.code, source, value);
        self.notes.extend(errors.into_iter().map(|message| FactNote { file: file.clone(), message }));
        let dep = |d: Declaration| Dependency {
            name: d.name,
            written: d.written,
            declared: d.range.clone(),
            version: d.version,
            resolved_by: VersionSource::Declaration,
            file: file.clone(),
        };
        entries.into_iter().map(|d| (d.name.clone(), dep(d))).collect()
    }

    /// The parsed manifests of a source in a unit: its files without wildcards read from disk, its globs matched
    /// against the unit's files.
    fn manifests(&mut self, source: &DepSource, unit: &Unit) -> Result<Vec<(String, Value)>, FactsError> {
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
            let Some(text) = self.files.text(&path) else {
                continue;
            };
            match source.format.parse(&text) {
                Ok(v) => out.push((path, v)),
                Err(message) if source.strict && unit.kind() == UnitKind::Root => {
                    return Err(FactsError::Manifest { file: path, message });
                }
                Err(message) => self.notes.push(FactNote { file: path, message }),
            }
        }
        Ok(out)
    }

    /// The versions the locks at a project root resolve, by ecosystem then normalised name: the first lock holding
    /// a package, by rank, wins (03.25). Read once per project root.
    fn locked(&mut self, root: &Unit) -> Resolved {
        if let Some(l) = self.locks.get(root.dir()) {
            return l.clone();
        }
        let (eco, code) = (self.eco, self.code);
        let mut out = Resolved::new();
        for lock in &eco.locks {
            let Some(path) = join(root.dir(), &lock.lock) else { continue };
            let Some(entries) = self.lock_entries(lock, &path) else {
                continue;
            };
            let map = out.entry(lock.ecosystem.clone()).or_default();
            for e in entries {
                let name = normalise(eco, code, &lock.ecosystem, &e.name);
                map.entry(name).or_insert_with(|| (path.clone(), e.version));
            }
        }
        self.locks.insert(root.dir().to_owned(), out.clone());
        out
    }

    /// The entries of a lock at `path`: none when it is missing, the reader's error noted when it cannot be read.
    fn lock_entries(&mut self, lock: &Lock, path: &str) -> Option<Vec<Locked>> {
        let text = self.files.text(path)?;
        let read = self.code.read_lock(&lock.reader, &text);
        read.map_err(|e| self.notes.push(FactNote { file: path.to_owned(), message: e.message })).ok()
    }
}

/// A dependency with the version its project root's locks give it, if they hold it (03.25).
fn resolved(mut dep: Dependency, locked: Option<&BTreeMap<String, (String, DepVersion)>>) -> Dependency {
    if let Some((lock, version)) = locked.and_then(|m| m.get(&dep.name)) {
        dep.version = version.clone();
        dep.resolved_by = VersionSource::Lock(lock.clone());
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

/// Whether `name`, a path relative to its unit, is one of the source's manifests: a glob matched against it, a
/// literal name equal to it or to its file name.
pub fn reads_file(source: &DepSource, name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    source
        .files
        .iter()
        .any(|f| if f.is_literal() { f.as_str() == name || f.as_str() == base } else { f.is_match(name) })
}

/// The packages a manifest's text declares (03.24), as `<ecosystem>:<name>` normalised: every dependency source
/// of `sources` whose files name `path` (relative to its unit) read from `text`; none when no source reads it or it
/// does not parse.
pub fn declared_in(
    sources: &[DepSource],
    code: &dyn EcosystemCode,
    path: &str,
    text: &str,
) -> BTreeSet<(EcosystemId, String)> {
    sources
        .iter()
        .filter(|source| reads_file(source, path))
        .filter_map(|source| Some((source, source.format.parse(text).ok()?)))
        .flat_map(|(source, value)| {
            let (found, _) = declarations(code, source, &value);
            found.into_iter().map(move |d| (source.ecosystem.clone(), d.name))
        })
        .collect()
}

/// What `value`, a manifest of `source` parsed by its format, declares, in reading order (within a file the last of
/// a name wins, 03.24): each `read` entry's key walked, its `form` code called, `skip` names left out, names
/// normalised. The second list holds the `form` code's errors.
pub fn declarations(code: &dyn EcosystemCode, source: &DepSource, value: &Value) -> (Vec<Declaration>, Vec<String>) {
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

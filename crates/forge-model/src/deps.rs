//! A unit's dependencies (spec 03.22–03.29): read from its dependency sources in rank order through the
//! ecosystems' `form` code, versions resolved from its project root's locks through their `lock-reader` code.

use std::collections::BTreeMap;

use forge_core::version::{Prerelease, Version, VersionRange};
use forge_packs::ids::{EcosystemId, SourceName};
use forge_packs::model::code::FormShape;
use forge_packs::model::ecosystem::{DepRead, DepSource, EcosystemIndex, Lock};
use serde_json::Value;

use crate::error::FactsError;
use crate::files::{RepoFiles, join};
use crate::ports::{Declared, EcosystemCode, FormEntry, FormInput, Locked};
use crate::units::{Unit, UnitKind};
use forge_core::glob::has_wildcard;
use forge_core::keypath::KeyPath;

/// A dependency's version (03.25, 03.26).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepVersion {
    /// Resolved from a lock, or the lowest the declaration allows.
    Known(Version),
    /// It cannot be read (`workspace:*`, a URL): it satisfies every range.
    Unreadable,
}

impl DepVersion {
    /// Whether it is in `range` (pre-releases compared loosely; an unreadable version is in every range).
    pub fn satisfies(&self, range: &VersionRange) -> bool {
        match self {
            DepVersion::Known(v) => range.contains(v, Prerelease::Included),
            DepVersion::Unreadable => true,
        }
    }
}

impl std::fmt::Display for DepVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DepVersion::Known(v) => v.fmt(f),
            DepVersion::Unreadable => f.write_str("an unreadable version"),
        }
    }
}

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
type Resolved = BTreeMap<EcosystemId, BTreeMap<String, (String, String)>>;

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
        let (entries, errors) = declarations(self.eco, self.code, source, value);
        self.notes.extend(errors.into_iter().map(|message| FactNote { file: file.clone(), message }));
        let dep = |d: Declaration| Dependency {
            name: d.name,
            written: d.written,
            declared: d.range.clone(),
            version: lowest(&d.version),
            resolved_by: VersionSource::Declaration,
            file: file.clone(),
        };
        entries.into_iter().map(|d| (d.name.clone(), dep(d))).collect()
    }

    /// The parsed manifests of a source in a unit: its files without wildcards read from disk, its globs matched
    /// against the unit's files.
    fn manifests(&mut self, source: &DepSource, unit: &Unit) -> Result<Vec<(String, Value)>, FactsError> {
        let glob_hits = |f: &String| -> Vec<String> {
            let glob = forge_core::glob::Glob::new(f, forge_core::glob::Dialect::FILES);
            let hits = |glob: forge_core::glob::Glob| {
                unit.files().iter().filter(|r| self.files.hits(&glob, unit.dir(), r)).cloned().collect()
            };
            glob.map(hits).unwrap_or_default()
        };
        let names: Vec<String> =
            source.files.iter().flat_map(|f| if has_wildcard(f) { glob_hits(f) } else { vec![f.clone()] }).collect();
        let mut out = Vec::new();
        for path in names.iter().map(|name| unit.path_of(name)) {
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
            let path = join(root.dir(), &lock.lock);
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
fn resolved(mut dep: Dependency, locked: Option<&BTreeMap<String, (String, String)>>) -> Dependency {
    if let Some((lock, version)) = locked.and_then(|m| m.get(&dep.name)) {
        dep.version = Version::coerce(version).map_or(DepVersion::Unreadable, DepVersion::Known);
        dep.resolved_by = VersionSource::Lock(lock.clone());
        dep.declared = None;
    }
    dep
}

/// A package name as its ecosystem compares it (03.27): its `names` code applied.
pub fn normalise(eco: &EcosystemIndex, code: &dyn EcosystemCode, ecosystem: &EcosystemId, name: &str) -> String {
    match eco.ecosystems.get(ecosystem).and_then(|e| e.names.as_ref()) {
        Some(names) => code.normalise(names, name),
        None => name.to_owned(),
    }
}

/// One dependency a dependency source reads from a manifest (03.24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The name, normalised by its ecosystem's `names` code.
    pub name: String,
    /// The name as the manifest writes it.
    pub written: String,
    /// The version it declares.
    pub version: Declared,
    /// The shape of the entry it was read from (a `pin` names the package manager, which no lock resolves).
    pub shape: FormShape,
    /// The range it declares, when it declares one (06.158).
    pub range: Option<VersionRange>,
}

/// Whether `name`, a path relative to its unit, is one of the source's manifests: a glob matched against it, a
/// literal name equal to it or to its file name.
pub fn reads_file(source: &DepSource, name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    source.files.iter().any(|f| {
        if has_wildcard(f) {
            forge_core::glob::Glob::new(f, forge_core::glob::Dialect::FILES).is_ok_and(|g| g.is_match(name))
        } else {
            f == name || f == base
        }
    })
}

/// What `value`, a manifest of `source` parsed by its format, declares, in reading order (within a file the last of
/// a name wins, 03.24): each `read` entry's key walked, its `form` code called, `skip` names left out, names
/// normalised. The second list holds the `form` code's errors.
pub fn declarations(
    eco: &EcosystemIndex,
    code: &dyn EcosystemCode,
    source: &DepSource,
    value: &Value,
) -> (Vec<Declaration>, Vec<String>) {
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    for read in &source.read {
        for input in read_inputs(read, value) {
            let input = match (&input, read.shape) {
                (Value::String(text), FormShape::Text) => FormInput::Text(text),
                (v, _) => FormInput::Value(v),
            };
            match code.read_form(&read.form, input) {
                Ok(entries) => out.extend(entries.into_iter().filter(|e| !read.skip.contains(&e.name)).map(
                    |FormEntry { name: written, version, range }| Declaration {
                        name: normalise(eco, code, &source.ecosystem, &written),
                        written,
                        version,
                        shape: read.shape,
                        range,
                    },
                )),
                Err(e) => errors.push(e.message),
            }
        }
    }
    (out, errors)
}

/// The values a `read` entry's `form` code reads in a manifest: the whole of it for a text form or without a key,
/// else what its key reaches (each value, for a wildcard key).
fn read_inputs(read: &DepRead, value: &Value) -> Vec<Value> {
    match (&read.key, read.shape) {
        (_, FormShape::Text) | (None, _) => vec![value.clone()],
        (Some(key), _) => match KeyPath::parse(key) {
            Ok(path) if path.is_wild() => path.matches(value).into_iter().map(|m| m.value).collect(),
            Ok(path) => path.value(value).into_iter().collect(),
            Err(_) => Vec::new(),
        },
    }
}
/// A declaration's version without a lock: the lowest it allows (03.25), unreadable when it names none.
fn lowest(declared: &Declared) -> DepVersion {
    match declared {
        Declared::Range(r) => r.lowest().map_or(DepVersion::Unreadable, DepVersion::Known),
        Declared::Exact(v) => DepVersion::Known(v.clone()),
        Declared::Unreadable => DepVersion::Unreadable,
    }
}

//! A unit's dependencies (spec 03.22–03.29): read from its dependency sources in rank order through the
//! ecosystems' `form` code, versions resolved from its project root's locks through their `lock-reader` code.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::{Prerelease, Version, VersionRange};
use forge_packs::ids::{EcosystemId, SourceName};
use forge_packs::model::code::FormShape;
use forge_packs::model::ecosystem::{DepSource, EcosystemIndex};
use serde_json::Value;

use crate::error::FactsError;
use crate::files::{RepoFiles, join};
use crate::ports::{Declared, EcosystemCode, FormEntry, FormInput};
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
    /// The manifest that declares it (repository path).
    pub file: String,
}

/// A package manager a unit's manifests pin (03.29, 03.36).
#[derive(Debug, Clone)]
pub struct Pin {
    /// The package manager.
    pub manager: String,
    /// Its pinned version.
    pub version: DepVersion,
    /// The manifest that pins it (repository path).
    pub file: String,
}

/// A unit's dependencies, pins and the sources that declare something.
#[derive(Debug, Clone, Default)]
pub struct UnitDeps {
    by_ecosystem: BTreeMap<EcosystemId, BTreeMap<String, Dependency>>,
    pins: Vec<Pin>,
    declaring: BTreeSet<SourceName>,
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

    /// The pins its manifests make, in source order.
    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    /// Whether the named dependency source declares a dependency here (`declares`).
    pub fn declares(&self, source: &SourceName) -> bool {
        self.declaring.contains(source)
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
        let mut origin: BTreeMap<(EcosystemId, String), usize> = BTreeMap::new();
        let mut declared: Vec<(EcosystemId, Dependency)> = Vec::new();
        for (index, source) in self.eco.dependencies.iter().enumerate() {
            for (file, value) in self.manifests(source, unit)? {
                // Within a file the last declaration of a name wins (03.24).
                let mut in_file: BTreeMap<String, Dependency> = BTreeMap::new();
                let (entries, errors) = declarations(self.eco, self.code, source, &value);
                self.notes.extend(errors.into_iter().map(|message| FactNote { file: file.clone(), message }));
                for d in entries {
                    if d.pin {
                        out.pins.push(Pin { manager: d.name.clone(), version: lowest(&d.version), file: file.clone() });
                    }
                    let dep = Dependency {
                        name: d.name.clone(),
                        written: d.written,
                        version: lowest(&d.version),
                        resolved_by: VersionSource::Declaration,
                        file: file.clone(),
                    };
                    in_file.insert(d.name, dep);
                }
                if !in_file.is_empty()
                    && let Some(n) = &source.name
                {
                    out.declaring.insert(n.clone());
                }
                for (name, dep) in in_file {
                    let key = (source.ecosystem.clone(), name);
                    match origin.get(&key) {
                        // Across sources the first stays, unless the later one replaces (03.24).
                        Some(&at) if at != index && !source.replaces => {}
                        _ => {
                            origin.insert(key.clone(), index);
                            declared.retain(|(e, d)| !(e == &key.0 && d.name == key.1));
                            declared.push((source.ecosystem.clone(), dep));
                        }
                    }
                }
            }
        }
        let locked = self.locked(project_root);
        for (ecosystem, mut dep) in declared {
            if let Some((lock, version)) = locked.get(&ecosystem).and_then(|m| m.get(&dep.name)) {
                dep.version = Version::coerce(version).map_or(DepVersion::Unreadable, DepVersion::Known);
                dep.resolved_by = VersionSource::Lock(lock.clone());
            }
            out.by_ecosystem.entry(ecosystem).or_default().insert(dep.name.clone(), dep);
        }
        Ok(out)
    }

    /// The parsed manifests of a source in a unit: its files without wildcards read from disk, its globs matched
    /// against the unit's files.
    fn manifests(&mut self, source: &DepSource, unit: &Unit) -> Result<Vec<(String, Value)>, FactsError> {
        let mut names: Vec<String> = Vec::new();
        for f in &source.files {
            if has_wildcard(f) {
                let Ok(glob) = forge_core::glob::Glob::new(f, forge_core::glob::Dialect::FILES) else {
                    continue;
                };
                names.extend(unit.files().iter().filter(|r| self.files.hits(&glob, unit.dir(), r)).cloned());
            } else {
                names.push(f.clone());
            }
        }
        let mut out = Vec::new();
        for name in names {
            let path = unit.path_of(&name);
            let Some(text) = self.files.text(&path) else {
                continue;
            };
            let parsed = source.format.parse(&text);
            match parsed {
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
        let mut out = Resolved::new();
        for lock in &self.eco.locks {
            let path = join(root.dir(), &lock.lock);
            let Some(text) = self.files.text(&path) else {
                continue;
            };
            match self.code.read_lock(&lock.reader, &text) {
                Ok(entries) => {
                    let map = out.entry(lock.ecosystem.clone()).or_default();
                    for e in entries {
                        let name = normalise(self.eco, self.code, &lock.ecosystem, &e.name);
                        map.entry(name).or_insert_with(|| (path.clone(), e.version));
                    }
                }
                Err(e) => self.notes.push(FactNote { file: path, message: e.message }),
            }
        }
        self.locks.insert(root.dir().to_owned(), out.clone());
        out
    }
}

/// A package name as its ecosystem compares it (03.27): its `names` code applied.
pub fn normalise(eco: &EcosystemIndex, code: &dyn EcosystemCode, ecosystem: &EcosystemId, name: &str) -> String {
    match eco.ecosystems.get(ecosystem).and_then(|e| e.names.as_ref()) {
        Some(names) => code.normalise(names, name),
        None => name.to_owned(),
    }
}

/// One entry a dependency source reads from a manifest (03.24): a dependency, or a package manager's pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The name, normalised by its ecosystem's `names` code.
    pub name: String,
    /// The name as the manifest writes it.
    pub written: String,
    /// The version it declares.
    pub version: Declared,
    /// A package manager's pin (03.29), not a dependency.
    pub pin: bool,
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
        let inputs: Vec<Value> = match (&read.key, read.shape) {
            (_, FormShape::Text) | (None, _) => vec![value.clone()],
            // A wildcard key reads each value it reaches.
            (Some(key), _) => match KeyPath::parse(key) {
                Ok(path) if path.is_wild() => path.matches(value).into_iter().map(|m| m.value).collect(),
                Ok(path) => path.value(value).into_iter().collect(),
                Err(_) => Vec::new(),
            },
        };
        for input in inputs {
            let input = match (&input, read.shape) {
                (Value::String(text), FormShape::Text) => FormInput::Text(text),
                (v, _) => FormInput::Value(v),
            };
            let entries = match code.read_form(&read.form, input) {
                Ok(e) => e,
                Err(e) => {
                    errors.push(e.message);
                    continue;
                }
            };
            for entry in entries {
                let (written, version, pin) = match entry {
                    FormEntry::Dependency { name, version } => (name, version, false),
                    FormEntry::Pin { manager, version } => (manager, version, true),
                };
                if read.skip.contains(&written) {
                    continue;
                }
                let name = normalise(eco, code, &source.ecosystem, &written);
                out.push(Declaration { name, written, version, pin });
            }
        }
    }
    (out, errors)
}

/// A declaration's version without a lock: the lowest it allows (03.25), unreadable when it names none.
fn lowest(declared: &Declared) -> DepVersion {
    match declared {
        Declared::Range(r) => r.lowest().map_or(DepVersion::Unreadable, DepVersion::Known),
        Declared::Exact(v) => DepVersion::Known(v.clone()),
        Declared::Unreadable => DepVersion::Unreadable,
    }
}

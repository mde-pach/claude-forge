//! Units (spec 03): the repository's root and its workspace packages, each with its project root and its own
//! files; and [`Where`], the units something applies in.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use forge_core::glob::{Dialect, GlobEntry, Globs};
use forge_packs::model::ecosystem::{EcosystemIndex, Members};
use forge_packs::model::values::{Place, Places};

use crate::deps::named_in;
use crate::error::FactsError;
use forge_core::relpath::{ancestors, dir_of, join, name_of, under, within};

use crate::files::RepoFiles;
use crate::patterns::{By, PathPattern};
use crate::questions::dirs_of;

/// A unit, by its index in [`Units`]; the root is always the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitId(u32);

impl UnitId {
    /// The root unit.
    pub const ROOT: UnitId = UnitId(0);

    /// Its index in [`Units::all`].
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// What a unit is (spec 03 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// The repository's root: a project root.
    Root,
    /// A workspace package that is a project of its own (a manifest under a root that declares no workspace): its
    /// own project root.
    Project,
    /// A workspace package a project root's declaration names.
    Member {
        /// The unit whose declaration names it.
        project_root: UnitId,
    },
}

/// One unit.
#[derive(Debug, Clone)]
pub struct Unit {
    id: UnitId,
    dir: String,
    kind: UnitKind,
    files: Vec<String>,
}

impl Unit {
    /// Its id.
    pub fn id(&self) -> UnitId {
        self.id
    }

    /// Its directory, repository-relative; `""` for the root.
    pub fn dir(&self) -> &str {
        &self.dir
    }

    /// What it is.
    pub fn kind(&self) -> UnitKind {
        self.kind
    }

    /// The unit whose workspace declaration names it, or itself (spec 03 "Project root").
    pub fn project_root(&self) -> UnitId {
        match self.kind {
            UnitKind::Root | UnitKind::Project => self.id,
            UnitKind::Member { project_root } => project_root,
        }
    }

    /// Its own files, relative to its directory: the repository files under it outside every unit nested in it
    /// (for the root: outside every other unit).
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The repository path of a path relative to its directory (`None`: absolute, or above the repository).
    pub fn path_of(&self, rel: &str) -> Option<String> {
        join(&self.dir, rel)
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.dir.is_empty() { f.write_str("the root") } else { f.write_str(&self.dir) }
    }
}

/// Every unit of a repository, the root first.
#[derive(Debug, Clone)]
pub struct Units {
    units: Vec<Unit>,
}

impl Units {
    /// Every unit, the root first, then packages by directory.
    pub fn all(&self) -> &[Unit] {
        &self.units
    }

    /// A unit.
    pub fn get(&self, id: UnitId) -> &Unit {
        // A UnitId is only made by this type, for its own units.
        &self.units[id.index()]
    }

    /// The root unit.
    pub fn root(&self) -> &Unit {
        &self.units[0]
    }

    /// The unit holding the repository path `path`: the deepest whose directory is at or above it (a unit's own
    /// directory is that unit; every path is under the root).
    pub fn of_path(&self, path: &str) -> UnitId {
        forge_core::relpath::deepest(self.units.iter().map(|u| u.dir.as_str()), path)
            .and_then(|dir| self.of_dir(dir))
            .unwrap_or(UnitId::ROOT)
    }

    /// The unit of a directory, if one is.
    pub fn of_dir(&self, dir: &str) -> Option<UnitId> {
        self.units.iter().find(|u| u.dir == dir).map(|u| u.id)
    }

    /// The units `places` name from `unit`, in order.
    pub fn in_places(&self, places: &Places, unit: UnitId) -> Vec<UnitId> {
        let project = |u: UnitId| self.get(u).project_root();
        let mut out: Vec<UnitId> = Vec::new();
        let place = |p: Place| match p {
            Place::Unit => vec![unit],
            Place::Project => vec![project(unit)],
            Place::Repository => vec![UnitId::ROOT],
            Place::Workspace => self.all().iter().map(Unit::id).filter(|u| project(*u) == project(unit)).collect(),
        };
        for u in places.iter().flat_map(place) {
            if !out.contains(&u) {
                out.push(u);
            }
        }
        out
    }

    /// The unit holding `id`'s directory, one level up; `None` at the root.
    pub fn parent(&self, id: UnitId) -> Option<UnitId> {
        let dir = self.get(id).dir();
        (!dir.is_empty()).then(|| self.of_path(forge_core::relpath::dir_of(dir)))
    }

    /// The units' directories, in order.
    pub(crate) fn dirs(&self) -> Vec<String> {
        self.units.iter().map(|u| u.dir.clone()).collect()
    }

    /// Finds the units (03.19–03.21).
    pub(crate) fn discover(eco: &EcosystemIndex, files: &RepoFiles) -> Result<Units, FactsError> {
        let found = unit_dirs(eco, files)?;
        let id = |i: usize| UnitId(u32::try_from(i + 1).unwrap_or(u32::MAX));
        let index: BTreeMap<&str, UnitId> = found.iter().enumerate().map(|(i, (d, _))| (d.as_str(), id(i))).collect();
        let mut units = vec![Unit { id: UnitId::ROOT, dir: String::new(), kind: UnitKind::Root, files: Vec::new() }];
        for (i, (dir, root)) in found.iter().enumerate() {
            let kind = match root {
                None => UnitKind::Project,
                Some(r) => UnitKind::Member { project_root: index.get(r.as_str()).copied().unwrap_or(UnitId::ROOT) },
            };
            units.push(Unit { id: id(i), dir: dir.clone(), kind, files: Vec::new() });
        }
        let mut out = Units { units };
        for f in files.paths() {
            let id = out.of_path(f);
            let unit = &mut out.units[id.index()];
            let rel = if unit.dir.is_empty() { f.as_str() } else { &f[unit.dir.len() + 1..] };
            unit.files.push(rel.to_owned());
        }
        Ok(out)
    }
}

/// The units' directories, sorted, each with the directory of its project root (`None`: it is a project root;
/// `""`: the repository's).
fn unit_dirs(eco: &EcosystemIndex, files: &RepoFiles) -> Result<Vec<(String, Option<String>)>, FactsError> {
    let members = &eco.workspace_members;
    let (manifests, candidates) = candidates(eco, files);
    let mut roots: BTreeMap<String, Option<Globs>> = BTreeMap::new();
    roots.insert(String::new(), declared(members, files, "")?);
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for dir in candidates {
        let manifest = manifests.contains(dir);
        let root = ancestors(dir_of(dir)).find(|a| roots.contains_key(*a)).unwrap_or("").to_owned();
        let below = within(&root, dir).unwrap_or(dir);
        // A declared directory without a manifest is a member only where no member above it was found.
        let inside_member = || found.iter().any(|(d, r)| r.is_some() && under(d, dir));
        match &roots[&root] {
            Some(decl) if decl.is_match(below) && (manifest || !inside_member()) => {
                found.push((dir.to_owned(), Some(root)));
            }
            Some(_) => {}
            None if manifest => {
                found.push((dir.to_owned(), None));
                roots.insert(dir.to_owned(), declared(members, files, dir)?);
            }
            None => {}
        }
    }
    found.sort();
    Ok(found)
}

/// The directories holding a manifest, and the candidate units: every directory holding a file, not skipped,
/// shallow first so a directory's project root is known before it is judged. A manifest's directory may be a
/// project of its own, and a directory a declaration names is a member whether or not it holds a manifest (03.19).
fn candidates<'f>(eco: &EcosystemIndex, files: &'f RepoFiles) -> (BTreeSet<&'f str>, Vec<&'f str>) {
    let named = eco.workspace_packages.iter().flat_map(|name| holding(files, name));
    let manifests: BTreeSet<&str> = named.filter(|d| !d.is_empty()).collect();
    // the directories a declaration names are asked with it ([`declared`])
    let candidates = dirs_of(files.paths().iter().map(String::as_str));
    let mut ordered: Vec<&str> = candidates.into_iter().filter(|d| !skipped(eco, files, d)).collect();
    ordered.sort_by_key(|d| (d.matches('/').count(), *d));
    (manifests, ordered)
}

/// The directories holding `name`, what makes one a unit: a file, whose name can be a glob, or a folder (`cue.mod/`).
fn holding<'f>(files: &'f RepoFiles, name: &str) -> Vec<&'f str> {
    let Some(named) = PathPattern::named(name.trim_end_matches('/')) else { return Vec::new() };
    if !name.ends_with('/') {
        return files.matching(&[named]).into_iter().map(dir_of).collect();
    }
    let folders = dirs_of(files.paths().iter().map(String::as_str)).into_iter();
    let found = folders.filter(|d| named.glob.is_match(name_of(d))).map(dir_of).collect();
    files.asked_dirs(&[named]);
    found
}

/// 03.21: whether nothing looks for packages in `dir`, nor in what it holds.
fn skipped(eco: &EcosystemIndex, files: &RepoFiles, dir: &str) -> bool {
    !is_safe(dir)
        || ancestors(dir).filter(|d| !d.is_empty()).any(|d| {
            let seg = name_of(d);
            eco.workspace_skip.iter().any(|s| s == seg) || seg.starts_with('.') || files.vendored().holds(d)
        })
}

/// 03.76: the directories of the projects of a kind of package, sorted: each one holding `manifest`, a file or a folder
/// (`app/`), that is no
/// member of the workspace of such a project above it. Units are not asked: a directory a workspace excludes, or does
/// not name, is a project here and no unit.
pub(crate) fn projects(eco: &EcosystemIndex, files: &RepoFiles, manifest: &str) -> Result<Vec<String>, FactsError> {
    let members: Vec<Members> =
        eco.workspace_members.iter().filter(|m| m.of.iter().any(|of| of == manifest)).cloned().collect();
    let mut dirs = holding(files, manifest);
    dirs.retain(|d| d.is_empty() || !skipped(eco, files, d));
    dirs.sort_by_key(|d| (d.split('/').count(), !d.is_empty(), *d));
    let mut found: BTreeMap<String, Option<Globs>> = BTreeMap::new();
    for dir in dirs {
        let above = ancestors(dir_of(dir)).find(|a| !dir.is_empty() && found.contains_key(*a));
        let named = |root: &str| found[root].as_ref().is_some_and(|d| d.is_match(within(root, dir).unwrap_or(dir)));
        if !above.is_some_and(named) {
            found.insert(dir.to_owned(), declared(&members, files, dir)?);
        }
    }
    Ok(found.into_keys().collect())
}

/// Characters a unit's path may hold (03.21).
fn is_safe(dir: &str) -> bool {
    !dir.is_empty()
        && dir.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'+' | b'/' | b'-'))
}

/// The packages the project root `base` declares, if it declares any: globs of directories relative to it, `!` (or an
/// `exclude` key's) entries removing, by the one list rule.
fn declared(members: &[Members], files: &RepoFiles, base: &str) -> Result<Option<Globs>, FactsError> {
    let mut entries = Vec::new();
    let clean = |g: &str| g.trim_start_matches("./").trim_end_matches('/').to_owned();
    for m in members {
        let mut named = Vec::new();
        for (_, file) in named_in(files, base, &m.files) {
            let Some(Ok(value)) = files.document(&file, m.format) else { continue };
            let globs = m.list.of(&value).or_else(|| m.default.clone()).unwrap_or_default();
            named.extend(globs.into_iter().map(|g| (file.clone(), g)));
        }
        for (file, g) in named {
            // a member names a directory: its trailing `/` is not a directory glob's
            let (excluded, body) = g.strip_prefix('!').map_or((m.exclude, g.as_str()), |rest| (true, rest));
            let written = format!("{}{}", if excluded { "!" } else { "" }, clean(body));
            let entry = GlobEntry::parse(&written, Dialect::Files)
                .map_err(|e| FactsError::Manifest { file: file.clone(), message: e.to_string() })?;
            entries.push(entry);
        }
    }
    let members = Globs::from_entries(entries);
    if members.is_empty() {
        return Ok(None);
    }
    let mut named = PathPattern::of(&members, By::Repository);
    if !base.is_empty() {
        named.iter_mut().for_each(|p| p.glob = p.glob.anchored(base));
    }
    files.asked_dirs(&named);
    Ok(Some(members))
}

/// Where something applies (spec 03.3): every unit (it holds in the root unit, or is placed everywhere), or some
/// units. "Nowhere" is not a `Where`: what applies nowhere is inactive, with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// Every unit.
    Everywhere,
    /// These units, never empty (the root among them only when something narrowed an everywhere, such as a
    /// replacement in another unit).
    Units(BTreeSet<UnitId>),
}

impl Where {
    /// The units a condition held in: everywhere when the root is one of them (03.3), `None` when there is none.
    pub fn of_units(units: BTreeSet<UnitId>) -> Option<Where> {
        if units.contains(&UnitId::ROOT) {
            Some(Where::Everywhere)
        } else if units.is_empty() {
            None
        } else {
            Some(Where::Units(units))
        }
    }

    /// Whether `unit` is in it.
    pub fn contains(&self, unit: UnitId) -> bool {
        match self {
            Where::Everywhere => true,
            Where::Units(s) => s.contains(&unit),
        }
    }

    /// The units in both; `None` when there is none.
    pub fn intersect(&self, other: &Where) -> Option<Where> {
        match (self, other) {
            (Where::Everywhere, w) | (w, Where::Everywhere) => Some(w.clone()),
            (Where::Units(a), Where::Units(b)) => {
                let both: BTreeSet<UnitId> = a.intersection(b).copied().collect();
                (!both.is_empty()).then_some(Where::Units(both))
            }
        }
    }

    /// The units of `self` that are not in `other`; `None` when there is none.
    pub fn minus(&self, other: &Where, units: &Units) -> Option<Where> {
        let left: BTreeSet<UnitId> = self.units(units).filter(|u| !other.contains(*u)).collect();
        if left.len() == units.all().len() {
            return Some(Where::Everywhere);
        }
        (!left.is_empty()).then_some(Where::Units(left))
    }

    /// Its units, in order.
    pub fn units<'a>(&'a self, units: &'a Units) -> impl Iterator<Item = UnitId> + 'a {
        units.all().iter().map(Unit::id).filter(move |u| self.contains(*u))
    }

    /// Its units' directories, in path order (the root as `""`).
    pub fn dirs(&self, units: &Units) -> Vec<String> {
        let mut dirs: Vec<String> = self.units(units).map(|u| units.get(u).dir().to_owned()).collect();
        dirs.sort();
        dirs
    }
}

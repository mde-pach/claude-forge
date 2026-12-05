//! Units (spec 03): the repository's root and its workspace packages, each with its project root and its own
//! files; and [`Where`], the units something applies in.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use forge_core::glob::{Dialect, Glob};
use forge_packs::model::ecosystem::EcosystemIndex;
use serde::Deserialize;

use crate::doc;
use crate::error::FactsError;
use crate::files::{RepoFiles, join};
use forge_packs::model::values::DataFormat;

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

    /// The repository path of one of its files.
    pub fn path_of(&self, rel: &str) -> String {
        join(&self.dir, rel)
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.dir.is_empty() {
            f.write_str("the root")
        } else {
            f.write_str(&self.dir)
        }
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

    /// The deepest unit holding the repository path `path`.
    pub fn of_path(&self, path: &str) -> UnitId {
        self.units
            .iter()
            .filter(|u| {
                !u.dir.is_empty()
                    && path
                        .strip_prefix(u.dir.as_str())
                        .is_some_and(|r| r.starts_with('/'))
            })
            .max_by_key(|u| u.dir.len())
            .map_or(UnitId::ROOT, |u| u.id)
    }

    /// The unit of a directory, if one is.
    pub fn of_dir(&self, dir: &str) -> Option<UnitId> {
        self.units.iter().find(|u| u.dir == dir).map(|u| u.id)
    }

    /// The units of a repository with no package: the root alone, holding every file.
    pub(crate) fn root_only(files: &RepoFiles) -> Units {
        Units {
            units: vec![Unit {
                id: UnitId::ROOT,
                dir: String::new(),
                kind: UnitKind::Root,
                files: files.paths().to_vec(),
            }],
        }
    }

    /// Finds the units (03.19–03.21).
    pub(crate) fn discover(eco: &EcosystemIndex, files: &RepoFiles) -> Result<Units, FactsError> {
        let members = eco
            .workspace_members
            .iter()
            .map(|s| {
                serde_json::from_value::<Member>(s.value().clone()).map_err(|e| {
                    FactsError::Section {
                        what: "workspaces.members",
                        message: e.to_string(),
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Every directory holding a file is a candidate: a manifest's directory may be a project of its own, and a
        // directory a declaration names is a member whether or not it holds a manifest (03.19).
        let skipped = |dir: &str| {
            let mut prefix = String::new();
            !is_safe(dir)
                || dir.split('/').any(|seg| {
                    prefix = join(&prefix, seg);
                    eco.workspace_skip.iter().any(|s| s == seg)
                        || seg.starts_with('.')
                        || files.is_vendored(&prefix)
                })
        };
        let mut manifests: BTreeSet<&str> = BTreeSet::new();
        let mut candidates: BTreeSet<&str> = BTreeSet::new();
        for f in files.paths() {
            let Some((dir, name)) = f.rsplit_once('/') else {
                continue;
            };
            if eco.workspace_packages.iter().any(|p| p == name) {
                manifests.insert(dir);
            }
            candidates.extend(ancestors(f).take_while(|a| !a.is_empty()));
        }
        candidates.retain(|d| !skipped(d));

        // Shallow first, so a directory's project root is known before it is judged.
        let mut ordered: Vec<&str> = candidates.into_iter().collect();
        ordered.sort_by_key(|d| (d.matches('/').count(), *d));
        let mut roots: BTreeMap<String, Option<Declared>> = BTreeMap::new();
        roots.insert(String::new(), declared(&members, files, "")?);
        let mut found: Vec<(String, Option<String>)> = Vec::new();
        for dir in ordered {
            let manifest = manifests.contains(dir);
            let root = ancestors(dir)
                .find(|a| roots.contains_key(*a))
                .unwrap_or("")
                .to_owned();
            let below = if root.is_empty() {
                dir
            } else {
                dir.strip_prefix(&format!("{root}/")).unwrap_or(dir)
            };
            // A declared directory without a manifest is a member only where no member above it was found.
            let inside_member = || {
                found
                    .iter()
                    .any(|(d, r)| r.is_some() && dir.starts_with(&format!("{d}/")))
            };
            match &roots[&root] {
                Some(decl) if decl.names(below) && (manifest || !inside_member()) => {
                    found.push((dir.to_owned(), Some(root)));
                }
                Some(_) => {}
                None if manifest => {
                    found.push((dir.to_owned(), None));
                    roots.insert(dir.to_owned(), declared(&members, files, dir)?);
                }
                None => {}
            }
        }
        found.sort();

        let mut units = vec![Unit {
            id: UnitId::ROOT,
            dir: String::new(),
            kind: UnitKind::Root,
            files: Vec::new(),
        }];
        let index: BTreeMap<String, UnitId> = found
            .iter()
            .enumerate()
            .map(|(i, (d, _))| (d.clone(), UnitId(u32::try_from(i + 1).unwrap_or(u32::MAX))))
            .collect();
        for (i, (dir, root)) in found.iter().enumerate() {
            let id = UnitId(u32::try_from(i + 1).unwrap_or(u32::MAX));
            let kind = match root {
                None => UnitKind::Project,
                Some(r) if r.is_empty() => UnitKind::Member {
                    project_root: UnitId::ROOT,
                },
                Some(r) => UnitKind::Member {
                    project_root: index.get(r).copied().unwrap_or(UnitId::ROOT),
                },
            };
            units.push(Unit {
                id,
                dir: dir.clone(),
                kind,
                files: Vec::new(),
            });
        }
        let mut out = Units { units };
        for f in files.paths() {
            let id = out.of_path(f);
            let unit = &mut out.units[id.index()];
            let rel = if unit.dir.is_empty() {
                f.as_str()
            } else {
                &f[unit.dir.len() + 1..]
            };
            unit.files.push(rel.to_owned());
        }
        Ok(out)
    }
}

/// Characters a unit's path may hold (03.21).
fn is_safe(dir: &str) -> bool {
    !dir.is_empty()
        && dir.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'+' | b'/' | b'-')
        })
}

/// The directories above `dir`, nearest first, then the root (`""`).
fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    dir.match_indices('/')
        .map(|(i, _)| &dir[..i])
        .rev()
        .chain(std::iter::once(""))
}

/// Where a project root's declaration lists its packages (spec 03 "Workspaces").
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    file: String,
    json: Option<String>,
    toml: Option<String>,
    yaml: Option<String>,
    #[serde(default)]
    exclude: bool,
    default: Option<Vec<String>>,
}

/// A project root's declared packages: globs relative to it, less its exclusions.
#[derive(Debug)]
struct Declared {
    include: Vec<Glob>,
    exclude: Vec<Glob>,
}

impl Declared {
    fn names(&self, dir: &str) -> bool {
        let slash = format!("{dir}/");
        self.include.iter().any(|g| g.is_match(dir))
            && !self
                .exclude
                .iter()
                .any(|g| g.is_match(dir) || g.is_match(&slash))
    }
}

/// The workspace `base` declares, if it declares one.
fn declared(
    members: &[Member],
    files: &RepoFiles,
    base: &str,
) -> Result<Option<Declared>, FactsError> {
    let mut include = Vec::new();
    let mut exclude = Vec::new();
    let clean = |g: &str| g.trim_start_matches("./").trim_end_matches('/').to_owned();
    for m in members {
        let (format, key) = match (&m.json, &m.toml, &m.yaml) {
            (Some(k), _, _) => (DataFormat::Jsonc, k),
            (_, Some(k), _) => (DataFormat::Toml, k),
            (_, _, Some(k)) => (DataFormat::Yaml, k),
            _ => continue,
        };
        let Some(text) = files.text(&join(base, &m.file)) else {
            continue;
        };
        let Ok(value) = doc::parse(format, &text) else {
            continue;
        };
        let globs: Vec<String> = match doc::navigate(&value, key) {
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => m.default.clone().unwrap_or_default(),
        };
        for g in globs {
            let (list, text) = match g.strip_prefix('!') {
                Some(rest) => (&mut exclude, clean(rest)),
                None if m.exclude => (&mut exclude, clean(&g)),
                None => (&mut include, clean(&g)),
            };
            let glob = Glob::new(&text, Dialect::FILES).map_err(|e| FactsError::Manifest {
                file: join(base, &m.file),
                message: e.to_string(),
            })?;
            list.push(glob);
        }
    }
    Ok((!include.is_empty()).then_some(Declared { include, exclude }))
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
        units
            .all()
            .iter()
            .map(Unit::id)
            .filter(move |u| self.contains(*u))
    }

    /// Its units' directories, in path order (the root as `""`).
    pub fn dirs(&self, units: &Units) -> Vec<String> {
        let mut dirs: Vec<String> = self
            .units(units)
            .map(|u| units.get(u).dir().to_owned())
            .collect();
        dirs.sort();
        dirs
    }
}

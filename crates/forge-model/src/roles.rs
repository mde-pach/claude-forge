//! File roles' effective patterns (spec 03.43–03.52): each role's tool-config parts that apply (else its default
//! files), then the roles `part_of` it, then `forge.yaml`'s change. Computed once per command; every site reads
//! the same patterns.
//!
//! The parts are pack data (forge-packs `model::role_config`, typed at load); `parts` and `source` are their one
//! interpreter.

mod index;
mod parts;
mod source;

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_packs::ids::RoleName;
use forge_packs::model::project::RoleChange;
use forge_packs::model::support::{RoleAnchor, RoleMarker};
use forge_packs::model::values::Polarity;
use forge_packs::{Catalog, ProjectConfig};

use crate::files::RepoFiles;
use crate::units::Units;
pub(crate) use index::RoleIndex;
use parts::from_config;

/// Where a role pattern comes from (03.50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternSource {
    /// The role file's `files`, or a part that reads nothing (`default`).
    Default,
    /// A tool's configuration file (repository path).
    Config(String),
    /// A role that is `part_of` this one.
    PartOf(RoleName),
    /// `forge.yaml`'s `roles` (07.34).
    ProjectConfig,
}

impl std::fmt::Display for PatternSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatternSource::Default => f.write_str("default"),
            PatternSource::Config(path) => f.write_str(path),
            PatternSource::PartOf(role) => write!(f, "part of {role}"),
            PatternSource::ProjectConfig => f.write_str("forge.yaml"),
        }
    }
}

/// One effective pattern of a role.
#[derive(Debug, Clone)]
pub struct RolePattern {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: String,
    /// What the glob is relative to (03.62): the role's `in` for its own globs, else the repository root.
    pub anchor: RoleAnchor,
    /// Where it comes from.
    pub source: PatternSource,
    compiled: Glob,
}

/// A role as this repository has it.
#[derive(Debug, Clone)]
pub struct EffectiveRole {
    name: RoleName,
    markers: BTreeSet<RoleMarker>,
    patterns: Vec<RolePattern>,
    notes: Vec<String>,
}

impl EffectiveRole {
    /// Its name.
    pub fn name(&self) -> &RoleName {
        &self.name
    }

    /// Its markers (03.51).
    pub fn markers(&self) -> &BTreeSet<RoleMarker> {
        &self.markers
    }

    /// Its effective patterns, in order.
    pub fn patterns(&self) -> &[RolePattern] {
        &self.patterns
    }

    /// What its tool configs said that Forge could not use (03.47), shown under the role.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Whether the repository path `path` is one of its files: a unit-relative glob is matched against the path
    /// within the deepest unit holding it (03.62).
    pub fn matches(&self, files: &RepoFiles, units: &Units, path: &str) -> bool {
        let unit = units.get(units.of_path(path));
        let dir = unit.dir();
        let within = if dir.is_empty() { path } else { &path[dir.len() + 1..] };
        let hit = |p: Polarity| {
            self.patterns.iter().any(|r| {
                r.polarity == p
                    && match r.anchor {
                        RoleAnchor::Repository => r.compiled.is_match(path) && files.reaches(&r.glob, path),
                        RoleAnchor::Unit if dir.is_empty() => r.compiled.is_match(path) && files.reaches(&r.glob, path),
                        RoleAnchor::Unit => {
                            r.compiled.is_match(within) && files.reaches(&format!("{dir}/{}", r.glob), path)
                        }
                    }
            })
        };
        hit(Polarity::Include) && !hit(Polarity::Exclude)
    }
}

/// A role's own patterns (before the roles part of it) and the notes its config gave.
type Own<'r> = BTreeMap<&'r RoleName, (Vec<Anchored>, Vec<String>)>;

/// A pattern as written, where it comes from, and what it is relative to.
type Anchored = (String, PatternSource, RoleAnchor);

/// Every role's effective patterns.
#[derive(Debug, Clone, Default)]
pub struct Roles {
    roles: BTreeMap<RoleName, EffectiveRole>,
}

impl Roles {
    /// A role (every role the catalog defines is here, active pack or not: 03.49).
    pub fn get(&self, name: &RoleName) -> Option<&EffectiveRole> {
        self.roles.get(name)
    }

    /// Every role, by name.
    pub fn all(&self) -> impl Iterator<Item = &EffectiveRole> {
        self.roles.values()
    }

    /// The roles carrying a marker.
    pub fn marked(&self, marker: RoleMarker) -> impl Iterator<Item = &EffectiveRole> {
        self.roles.values().filter(move |r| r.markers.contains(&marker))
    }

    /// Whether a repository path is a file of some role carrying `marker`.
    pub fn is_marked(&self, files: &RepoFiles, units: &Units, marker: RoleMarker, path: &str) -> bool {
        self.marked(marker).any(|r| r.matches(files, units, path))
    }

    /// Computes every role (03.43, 03.48).
    pub(crate) fn compute(catalog: &Catalog, config: &ProjectConfig, files: &RepoFiles) -> Roles {
        // Each role's own patterns: its config parts that apply, else its files; or forge.yaml's `set`.
        let mut own: Own<'_> = BTreeMap::new();
        for role in catalog.roles() {
            let mut notes = Vec::new();
            let patterns = match config.roles.get(&role.name) {
                Some(RoleChange::Set(globs)) => globs.patterns().map(|g| (g, PatternSource::ProjectConfig)).collect(),
                _ => from_config(role, files, &mut notes)
                    .unwrap_or_else(|| role.files.patterns().map(|g| (g, PatternSource::Default)).collect()),
            };
            // A role's own globs are relative to the unit; read and project patterns are repository paths (03.62).
            let patterns = patterns
                .into_iter()
                .map(|(g, source)| {
                    let anchor = match source {
                        PatternSource::Default => RoleAnchor::Unit,
                        _ => RoleAnchor::Repository,
                    };
                    (g, source, anchor)
                })
                .collect();
            own.insert(&role.name, (patterns, notes));
        }
        // Then the roles part of it, by name; then forge.yaml's `add`.
        let mut roles = BTreeMap::new();
        for role in catalog.roles() {
            let mut patterns: Vec<Anchored> = Vec::new();
            let project = |g| (g, PatternSource::ProjectConfig, RoleAnchor::Repository);
            match config.roles.get(&role.name) {
                // `set` replaces them all (03.43).
                Some(RoleChange::Set(globs)) => patterns.extend(globs.patterns().map(project)),
                change => {
                    gather(catalog, &own, &role.name, &mut patterns, &mut Vec::new());
                    if let Some(RoleChange::Add(globs)) = change {
                        patterns.extend(globs.patterns().map(project));
                    }
                }
            }
            let mut notes = own.get(&role.name).map(|(_, n)| n.clone()).unwrap_or_default();
            let mut seen = BTreeSet::new();
            let patterns = patterns
                .into_iter()
                .filter(|(g, _, anchor)| seen.insert((g.clone(), *anchor)))
                .filter_map(|(g, source, anchor)| {
                    let (polarity, glob) = match g.strip_prefix('!') {
                        Some(rest) => (Polarity::Exclude, rest.to_owned()),
                        None => (Polarity::Include, g),
                    };
                    // A pattern a tool's config gave may not compile: it is said under the role (03.47).
                    let compiled = Glob::new(&glob, Dialect::FILES).map_err(|e| notes.push(e.to_string())).ok()?;
                    Some(RolePattern { polarity, glob, anchor, source, compiled })
                })
                .collect();
            roles.insert(
                role.name.clone(),
                EffectiveRole { name: role.name.clone(), markers: role.markers.clone(), patterns, notes },
            );
        }
        Roles { roles }
    }
}

/// A role's own patterns, then those of each role part of it (by name), recursively. `part_of` is acyclic (03.45);
/// the stack only guards the walk.
fn gather(catalog: &Catalog, own: &Own<'_>, name: &RoleName, out: &mut Vec<Anchored>, stack: &mut Vec<RoleName>) {
    if stack.contains(name) {
        return;
    }
    let top = stack.is_empty();
    if let Some((patterns, _)) = own.get(name) {
        out.extend(patterns.iter().map(|(g, s, anchor)| {
            (g.clone(), if top { s.clone() } else { PatternSource::PartOf(name.clone()) }, *anchor)
        }));
    }
    stack.push(name.clone());
    for part in catalog.roles().filter(|r| r.part_of.contains(name)) {
        gather(catalog, own, &part.name, out, stack);
    }
    stack.pop();
}

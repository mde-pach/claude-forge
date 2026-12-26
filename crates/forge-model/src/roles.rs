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

use forge_core::glob::{GlobEntry, Globs, list_matches};
use forge_packs::ids::RoleName;
use forge_packs::model::project::RoleChange;
use forge_packs::model::support::RoleMarker;
use forge_packs::{Catalog, ProjectConfig};

use crate::files::RepoFiles;
use crate::patterns::{By, PathPattern, Vendored};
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
    /// The pattern: relative to the unit for the role's own globs, else to the repository root (03.62).
    pub pattern: PathPattern,
    /// Where it comes from.
    pub source: PatternSource,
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

    /// What its tool configs, and those of the roles part of it, said that Forge could not use (03.47), shown under the
    /// role.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Whether the repository path `path`, in the unit at `unit` (the deepest holding it, 03.62), is one of its files.
    pub fn matches(&self, vendored: &Vendored, unit: &str, path: &str) -> bool {
        let hits = |p: &PathPattern| vendored.hits(p.by, &p.glob, unit, path);
        list_matches(&self.patterns, |r| r.pattern.polarity, |r| hits(&r.pattern))
    }

    /// Its patterns alone.
    pub(crate) fn list(&self) -> Vec<PathPattern> {
        self.patterns.iter().map(|p| p.pattern.clone()).collect()
    }
}

/// A role's own patterns (before the roles part of it) and the notes its config gave.
type Own<'r> = BTreeMap<&'r RoleName, (Vec<RolePattern>, Vec<String>)>;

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

    /// Computes every role (03.43, 03.48).
    pub(crate) fn compute(catalog: &Catalog, config: &ProjectConfig, files: &RepoFiles) -> Roles {
        let project = |globs: &Globs| given(globs, &PatternSource::ProjectConfig);
        // Each role's own patterns: its config parts that apply, else its files; or forge.yaml's `set`.
        let mut own: Own<'_> = BTreeMap::new();
        for role in catalog.roles() {
            let mut notes = Vec::new();
            let patterns = match config.roles.get(&role.name) {
                Some(RoleChange::Set(globs)) => project(globs),
                _ => from_config(role, files, &mut notes).map_or_else(
                    || given(&role.files, &PatternSource::Default),
                    |read| read.into_iter().map(|(entry, source)| pattern(entry, source)).collect(),
                ),
            };
            own.insert(&role.name, (patterns, notes));
        }
        // Then the roles part of it, by name; then forge.yaml's `add`.
        let mut roles = BTreeMap::new();
        for role in catalog.roles() {
            let mut patterns: Vec<RolePattern> = Vec::new();
            let mut notes = Vec::new();
            match config.roles.get(&role.name) {
                // `set` replaces them all (03.43).
                Some(RoleChange::Set(globs)) => patterns.extend(project(globs)),
                change => {
                    gather(catalog, &own, &role.name, (&mut patterns, &mut notes), &mut Vec::new());
                    if let Some(RoleChange::Add(globs)) = change {
                        patterns.extend(project(globs));
                    }
                }
            }
            let mut seen = BTreeSet::new();
            patterns.retain(|p| seen.insert(p.pattern.to_string()));
            roles.insert(
                role.name.clone(),
                EffectiveRole { name: role.name.clone(), markers: role.markers.clone(), patterns, notes },
            );
        }
        Roles { roles }
    }
}

/// The patterns of `globs`, which come from `source`.
fn given(globs: &Globs, source: &PatternSource) -> Vec<RolePattern> {
    globs.entries().iter().map(|e| pattern(e.clone(), source.clone())).collect()
}

/// A pattern that comes from `source`: a role's own globs are relative to the unit, read and project patterns are
/// repository paths (03.62).
fn pattern(GlobEntry { polarity, glob }: GlobEntry, source: PatternSource) -> RolePattern {
    let by = if source == PatternSource::Default { By::Unit } else { By::Repository };
    RolePattern { pattern: PathPattern { polarity, by, glob }, source }
}

/// A role's own patterns and notes, then those of each role part of it (by name), recursively. `part_of` is acyclic
/// (03.45); the stack only guards the walk.
fn gather(
    catalog: &Catalog,
    own: &Own<'_>,
    name: &RoleName,
    (out, notes): (&mut Vec<RolePattern>, &mut Vec<String>),
    stack: &mut Vec<RoleName>,
) {
    if stack.contains(name) {
        return;
    }
    let top = stack.is_empty();
    if let Some((patterns, said)) = own.get(name) {
        let source = |p: &RolePattern| if top { p.source.clone() } else { PatternSource::PartOf(name.clone()) };
        out.extend(patterns.iter().map(|p| RolePattern { pattern: p.pattern.clone(), source: source(p) }));
        notes.extend(said.iter().cloned());
    }
    stack.push(name.clone());
    for part in catalog.roles().filter(|r| r.part_of.contains(name)) {
        gather(catalog, own, &part.name, (&mut *out, &mut *notes), stack);
    }
    stack.pop();
}

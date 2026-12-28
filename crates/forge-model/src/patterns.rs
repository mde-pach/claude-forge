//! Patterns over repository paths: one pattern of a list (a role's, a scope's, a condition's), what its glob is
//! matched against, and the vendored rule every one of them follows (03.15, 03.16). A path's unit, its roles and the
//! scopes holding it are decided from these alone, never from the repository's listing: [`PathRules`] answers them
//! without one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use forge_core::glob::{Dialect, Glob, GlobEntry, Globs, Polarity, list_matches};
use forge_core::relpath::{deepest, name_of, under, within};
use forge_packs::ids::RoleName;
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{Anchor, FilePattern, FilePatterns};
use serde::{Deserialize, Serialize};

use crate::plan::ScopePath;

/// What a pattern's glob is matched against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The path within the unit holding it (03.62).
    Unit,
    /// The repository path.
    Repository,
    /// The file's name alone, hidden names included (a language's files, 03.39).
    Name,
}

/// One pattern of a list. Written (its `Display`) and read back as text: `!` when it removes, `u`, `r` or `n` for
/// what it is matched against, the directories it goes down to, when there are, as JSON, then `:` and the glob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPattern {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// What its glob is matched against.
    pub by: By,
    /// The glob, without its `!`.
    pub glob: Glob,
    /// The directories it goes down to: it takes nothing in them.
    pub down_to: Vec<String>,
}

impl fmt::Display for PathPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bang = if self.polarity == Polarity::Exclude { "!" } else { "" };
        let by = match self.by {
            By::Unit => 'u',
            By::Repository => 'r',
            By::Name => 'n',
        };
        write!(f, "{bang}{by}")?;
        if !self.down_to.is_empty() {
            write!(f, "{}", serde_json::json!(self.down_to))?;
        }
        write!(f, ":{}", self.glob)
    }
}

impl PathPattern {
    /// The pattern `glob`, matched against `by` wherever that is.
    pub(crate) fn new(polarity: Polarity, by: By, glob: Glob) -> PathPattern {
        PathPattern { polarity, by, glob, down_to: Vec::new() }
    }

    /// The entries of `globs`, each matched against `by`.
    pub(crate) fn of(globs: &Globs, by: By) -> Vec<PathPattern> {
        let of = |e: &GlobEntry| PathPattern::new(e.polarity, by, e.glob.clone());
        globs.entries().iter().map(of).collect()
    }

    /// The files whose name `name` takes, wherever they are.
    pub(crate) fn of_name(name: Glob) -> PathPattern {
        PathPattern::new(Polarity::Include, By::Name, name)
    }

    /// The files named `name`, wherever they are; `None` when `name` is no glob.
    pub(crate) fn named(name: &str) -> Option<PathPattern> {
        Glob::new(name, Dialect::Names).ok().map(PathPattern::of_name)
    }

    /// The pattern its text says; `None` when it is not one.
    pub(crate) fn read(text: &str) -> Option<PathPattern> {
        let (polarity, rest) = Polarity::read(text);
        let (by, rest) = rest.split_at_checked(1)?;
        let (by, dialect) = match by {
            "u" => (By::Unit, Dialect::Files),
            "r" => (By::Repository, Dialect::Files),
            "n" => (By::Name, Dialect::Names),
            _ => return None,
        };
        let (down_to, rest) = if rest.starts_with(':') {
            (Vec::new(), rest)
        } else {
            let mut list = serde_json::Deserializer::from_str(rest).into_iter();
            (list.next()?.ok()?, &rest[list.byte_offset()..])
        };
        let glob = Glob::new(rest.strip_prefix(':')?, dialect).ok()?;
        Some(PathPattern { polarity, by, glob, down_to })
    }

    /// The patterns their texts say; `None` when one is not a pattern.
    pub(crate) fn read_all(texts: &[String]) -> Option<Vec<PathPattern>> {
        texts.iter().map(|t| PathPattern::read(t)).collect()
    }
}

/// Whether the list `patterns` holds the repository path `path`, in the unit at `unit`.
pub(crate) fn holds(patterns: &[PathPattern], vendored: &Vendored, unit: &str, path: &str) -> bool {
    list_matches(patterns, |p| p.polarity, |p| vendored.takes(p, unit, path))
}

/// The vendored directories (03.15): directories a path inside which matches a role marked `vendored`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Vendored(pub(crate) BTreeSet<String>);

impl Vendored {
    /// The directories.
    pub(crate) fn dirs(&self) -> impl Iterator<Item = &String> {
        self.0.iter()
    }

    /// Whether `dir` (repository-relative) is one.
    pub(crate) fn holds(&self, dir: &str) -> bool {
        self.0.contains(dir)
    }

    /// Whether `pattern` takes `path` in the unit at `unit`.
    pub(crate) fn takes(&self, pattern: &PathPattern, unit: &str, path: &str) -> bool {
        self.hits(pattern.by, &pattern.glob, unit, path) && !pattern.down_to.iter().any(|dir| under(dir, path))
    }

    /// Whether `glob`, matched against `by`, matches `path` in the unit at `unit` and reaches it (03.15, 03.16): each
    /// vendored directory on the path below what the glob is relative to is named literally by a segment of the glob.
    /// A name reaches wherever the file is.
    pub(crate) fn hits(&self, by: By, glob: &Glob, unit: &str, path: &str) -> bool {
        match by {
            By::Unit => within(unit, path).is_some_and(|rel| glob.is_match(rel)) && self.reaches(unit, glob, path),
            By::Repository => glob.is_match(path) && self.reaches("", glob, path),
            By::Name => glob.is_match(name_of(path)),
        }
    }

    fn reaches(&self, base: &str, glob: &Glob, path: &str) -> bool {
        if self.0.is_empty() {
            return true;
        }
        // Each directory of the path, as a prefix of it: no allocation on the path every glob of every file takes.
        path.match_indices('/').all(|(end, _)| {
            let dir = &path[..end];
            let seg = &dir[dir.rfind('/').map_or(0, |i| i + 1)..];
            !self.0.contains(dir) || under(dir, base) || glob.as_str().split('/').any(|g| g == seg)
        })
    }
}

/// What decides where a path belongs: its unit, and whether a role holds it.
pub trait Places {
    /// The directory of the unit holding `path`: the deepest at or above it.
    fn unit_dir(&self, path: &str) -> &str;
    /// Whether `role` holds the repository path `path`.
    fn has_role(&self, path: &str, role: &RoleName) -> bool;
    /// Whether a role carrying `marker` holds the repository path `path` (03.51).
    fn is_marked(&self, marker: RoleMarker, path: &str) -> bool;
    /// The vendored directories.
    fn vendored(&self) -> &Vendored;

    /// Whether the entry `e` of a list judged in the unit at `unit` takes `path` (03.18, 04.7). A unit glob is matched within the unit, one starting with `/` against the repository path, a role
    /// by its files, those its own glob matches within the unit; outside the repository only a unit glob takes a path, the absolute one (04.8).
    fn takes(&self, e: &FilePattern, unit: &str, path: ScopePath<'_>) -> bool {
        match (path, e) {
            (ScopePath::Repository(p), FilePattern::Glob { anchor, glob, .. }) => {
                let by = if *anchor == Anchor::Unit { By::Unit } else { By::Repository };
                self.vendored().hits(by, glob, unit, p)
            }
            (ScopePath::Repository(p), FilePattern::Role { role, within: of_them, .. }) => {
                self.has_role(p, role)
                    && of_them.as_ref().is_none_or(|glob| within(unit, p).is_some_and(|rel| glob.is_match(rel)))
            }
            (ScopePath::Outside(p), FilePattern::Glob { anchor: Anchor::Unit, glob, .. }) => {
                glob.is_match(p.trim_start_matches('/'))
            }
            (ScopePath::Outside(_), _) => false,
        }
    }

    /// Whether `list`, judged in the unit at `unit`, holds `path` (04.7): the one answer every site gives. A path of a unit
    /// below it is one of its own (a workspace's manifests, for its lock).
    fn holds(&self, list: &FilePatterns, unit: &str, path: ScopePath<'_>) -> bool {
        list.is_match(|e| self.takes(e, unit, path))
    }

    /// The directories of the inner repositories: the submodules, and the repositories nested in this one (08.5).
    fn inner(&self) -> &[String];

    /// Whether the repository path `path` is one Forge judges (08.5): not Forge's, git's or Claude Code's own, nor an
    /// inner repository's, nor of a role marked `excluded`.
    fn is_judged(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        !crate::files::is_forges_own(path)
            && !self.inner().iter().any(|dir| under(dir, path))
            && !self.is_marked(RoleMarker::Excluded, path)
    }
}

/// A role as [`PathRules`] keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RoleRule {
    marks: BTreeSet<RoleMarker>,
    patterns: Vec<String>,
}

/// The units, the vendored directories, the inner repositories and the roles' patterns of a repository, owned: what [`Places`] answers for any
/// path, listed or not, as the project facts answer it. Patterns are kept as text and compiled when a role is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathRules {
    units: Vec<String>,
    vendored: Vendored,
    inner: Vec<String>,
    roles: BTreeMap<RoleName, RoleRule>,
}

impl PathRules {
    /// The rules of these units' directories, vendored directories, inner repositories and roles.
    pub(crate) fn new<'r>(
        units: Vec<String>,
        vendored: Vendored,
        inner: Vec<String>,
        roles: impl Iterator<Item = &'r crate::EffectiveRole>,
    ) -> PathRules {
        let rule = |r: &crate::EffectiveRole| RoleRule {
            marks: r.markers().clone(),
            patterns: r.patterns().iter().map(|p| p.pattern.to_string()).collect(),
        };
        PathRules { units, vendored, inner, roles: roles.map(|r| (r.name().clone(), rule(r))).collect() }
    }

    /// The units' directories (the root as `""`).
    pub(crate) fn units(&self) -> &[String] {
        &self.units
    }

    fn role_holds(&self, role: &RoleRule, path: &str) -> bool {
        PathPattern::read_all(&role.patterns).is_some_and(|p| holds(&p, &self.vendored, self.unit_dir(path), path))
    }
}

impl Places for PathRules {
    fn unit_dir(&self, path: &str) -> &str {
        deepest(&self.units, path).map_or("", String::as_str)
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.roles.get(role).is_some_and(|r| self.role_holds(r, path))
    }

    fn is_marked(&self, marker: RoleMarker, path: &str) -> bool {
        self.roles.values().filter(|r| r.marks.contains(&marker)).any(|r| self.role_holds(r, path))
    }

    fn vendored(&self) -> &Vendored {
        &self.vendored
    }

    fn inner(&self) -> &[String] {
        &self.inner
    }
}

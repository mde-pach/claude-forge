//! A rule's scope in one unit (04.5–04.9), compiled: its globs anchored at the unit, its roles' files there.

use forge_core::glob::Glob;
use forge_packs::ids::RoleName;
use forge_packs::model::ecosystem::Language;
use forge_packs::model::items::{Scope, ScopeFiles, Scratch};
use forge_packs::model::values::{Anchor, FilePattern, Polarity};

use crate::facts::ProjectFacts;
use crate::units::UnitId;

/// A path a scope is asked about.
#[derive(Debug, Clone, Copy)]
pub enum ScopePath<'a> {
    /// A repository path.
    Repository(&'a str),
    /// An absolute path outside the repository (04.8).
    Outside(&'a str),
}

#[derive(Debug, Clone)]
enum ScopeEntry<'c> {
    /// `here`: the glob as it matches repository paths in the unit (a unit glob anchored at the unit's directory).
    Glob {
        polarity: Polarity,
        anchor: Anchor,
        written: &'c Glob,
        here: Glob,
    },
    Role {
        polarity: Polarity,
        role: &'c RoleName,
    },
}

impl<'c> ScopeEntry<'c> {
    /// A pattern of the scope in the unit at `dir`.
    fn of(pattern: &'c FilePattern, dir: &str) -> ScopeEntry<'c> {
        match pattern {
            FilePattern::Glob { polarity, anchor: Anchor::Unit, glob } if !dir.is_empty() => {
                ScopeEntry::Glob { polarity: *polarity, anchor: Anchor::Unit, written: glob, here: glob.anchored(dir) }
            }
            FilePattern::Glob { polarity, anchor, glob } => {
                ScopeEntry::Glob { polarity: *polarity, anchor: *anchor, written: glob, here: glob.clone() }
            }
            FilePattern::Role { polarity, role } => ScopeEntry::Role { polarity: *polarity, role },
        }
    }

    fn polarity(&self) -> Polarity {
        match self {
            ScopeEntry::Glob { polarity, .. } | ScopeEntry::Role { polarity, .. } => *polarity,
        }
    }

    /// Whether it matches `path` (a repository path, or a path `outside` it, which only unit globs match, as
    /// written).
    fn matches(&self, facts: &ProjectFacts<'c>, path: &str, outside: bool) -> bool {
        let reached = |glob: &Glob| glob.is_match(path) && facts.files().reaches(glob.as_str(), path);
        match self {
            ScopeEntry::Role { role, .. } => !outside && facts.has_role(path, role),
            ScopeEntry::Glob { anchor: Anchor::Repository, written, .. } => !outside && reached(written),
            ScopeEntry::Glob { written, .. } if outside => written.is_match(path),
            ScopeEntry::Glob { here, .. } => reached(here),
        }
    }

    /// Its patterns as repository globs, `!` before an exclusion: a role's effective patterns.
    fn globs(&self, facts: &ProjectFacts<'c>) -> Vec<String> {
        let bang = |exclude: bool| if exclude { "!" } else { "" };
        match self {
            ScopeEntry::Glob { polarity, here, .. } => {
                vec![format!("{}{}", bang(*polarity == Polarity::Exclude), here.as_str())]
            }
            ScopeEntry::Role { polarity, role } => {
                let patterns = facts.roles().get(role).into_iter().flat_map(|r| r.patterns());
                let neg = |p: Polarity| (*polarity == Polarity::Exclude) != (p == Polarity::Exclude);
                patterns.map(|p| format!("{}{}", bang(neg(p.polarity)), p.glob)).collect()
            }
        }
    }
}

/// A rule's scope in one unit (04.5–04.9), compiled: its globs anchored at the unit, its roles' files there.
#[derive(Debug, Clone)]
pub struct UnitScope<'c> {
    unit: UnitId,
    dir: String,
    language: Option<&'c Language>,
    entries: Option<Vec<ScopeEntry<'c>>>,
    scratch: Scratch,
    /// With `unformatted`, the scopes of the formatter rules active in the unit: their files are out (04.132).
    formatted: Vec<UnitScope<'c>>,
}

impl<'c> UnitScope<'c> {
    pub(super) fn compile(scope: &'c Scope, unit: UnitId, dir: &str, facts: &ProjectFacts<'c>) -> UnitScope<'c> {
        let language = scope.language.as_ref().and_then(|l| facts.catalog().ecosystems().languages.get(l));
        let entries = match &scope.files {
            ScopeFiles::All => None,
            ScopeFiles::Matching(patterns) => Some(patterns.entries().iter().map(|p| ScopeEntry::of(p, dir)).collect()),
        };
        UnitScope { unit, dir: dir.to_owned(), language, entries, scratch: scope.scratch, formatted: Vec::new() }
    }

    /// Leaves out the files these formatter scopes hold (04.132).
    pub(crate) fn leave_formatted(&mut self, formatters: Vec<UnitScope<'c>>) {
        self.formatted = formatters;
    }

    /// `scope` in `unit` (a catalogue's, 05.95; a rule's are compiled by the plan).
    pub fn of(scope: &'c Scope, unit: UnitId, facts: &ProjectFacts<'c>) -> UnitScope<'c> {
        UnitScope::compile(scope, unit, facts.units().get(unit).dir(), facts)
    }

    /// The unit.
    pub fn unit(&self) -> UnitId {
        self.unit
    }

    /// The language whose files it judges, if it names one.
    pub fn language(&self) -> Option<&'c Language> {
        self.language
    }

    /// Whether scratch files are judged too (04.9).
    pub fn scratch(&self) -> Scratch {
        self.scratch
    }

    /// Whether the rule judges `path` in this unit (04.5–04.8). A repository path must be one of this unit's.
    pub fn contains(&self, facts: &ProjectFacts<'c>, path: ScopePath<'_>) -> bool {
        let (path, outside) = match path {
            ScopePath::Repository(p) if facts.units().of_path(p) != self.unit || crate::files::is_forges_own(p) => {
                return false;
            }
            ScopePath::Repository(p) => (p, false),
            ScopePath::Outside(p) => (p.trim_start_matches('/'), true),
        };
        let name = path.rsplit('/').next().unwrap_or(path);
        // A language's globs say which names are its files, hidden names included; reaching the file is the
        // scope's job (03.15/03.16).
        if self.language.is_some_and(|l| !l.files.is_match(name)) {
            return false;
        }
        let hit = |entries: &[ScopeEntry<'c>], polarity: Polarity| {
            entries.iter().any(|e| e.polarity() == polarity && e.matches(facts, path, outside))
        };
        self.entries.as_ref().is_none_or(|e| hit(e, Polarity::Include) && !hit(e, Polarity::Exclude))
            && !self.formatted.iter().any(|f| {
                f.contains(facts, if outside { ScopePath::Outside(path) } else { ScopePath::Repository(path) })
            })
    }

    /// Its patterns as repository globs (`!` before an exclusion), roles expanded to their effective patterns and
    /// unit globs anchored at the unit: what a tool given the scope as arguments reads.
    pub fn globs(&self, facts: &ProjectFacts<'c>) -> Vec<String> {
        match &self.entries {
            None if self.dir.is_empty() => vec!["**".to_owned()],
            None => vec![format!("{}/**", self.dir)],
            Some(entries) => entries.iter().flat_map(|e| e.globs(facts)).collect(),
        }
    }

    /// The roles its include entries name when it is made of roles only and none holds a file here (04.7).
    pub(super) fn empty_roles(&self, facts: &ProjectFacts<'c>) -> Option<Vec<&'c RoleName>> {
        let entries = self.entries.as_ref()?;
        let mut roles = Vec::new();
        for e in entries {
            match e {
                ScopeEntry::Glob { polarity: Polarity::Include, .. } => return None,
                ScopeEntry::Role { polarity: Polarity::Include, role } => roles.push(*role),
                ScopeEntry::Glob { .. } | ScopeEntry::Role { .. } => {}
            }
        }
        let holds_file = |name: &&RoleName| facts.role_files_in(name, self.unit).next().is_some();
        (!roles.is_empty() && !roles.iter().any(holds_file)).then_some(roles)
    }
}

//! A rule's scope in one unit (04.5–04.9), compiled: its patterns relative to the unit, its roles' files there.

use forge_core::glob::{Polarity, list_matches};
use forge_core::relpath::join;
use forge_packs::Catalog;
use forge_packs::ids::RoleName;
use forge_packs::model::ecosystem::Language;
use forge_packs::model::items::{Scope, ScopeFiles, Scratch};
use forge_packs::model::values::{Anchor, FilePattern};
use serde::{Deserialize, Serialize};

use crate::facts::ProjectFacts;
use crate::patterns::{By, PathPattern, Places, name_of};
use crate::units::UnitId;

/// A path a scope is asked about.
#[derive(Debug, Clone, Copy)]
pub enum ScopePath<'a> {
    /// A repository path.
    Repository(&'a str),
    /// An absolute path outside the repository (04.8).
    Outside(&'a str),
}

/// One entry of a scope's files.
#[derive(Debug, Clone)]
enum Entry {
    Pattern(PathPattern),
    Role(Polarity, RoleName),
}

impl Entry {
    fn of(pattern: &FilePattern) -> Entry {
        match pattern {
            FilePattern::Glob { polarity, anchor, glob } => {
                let by = if *anchor == Anchor::Unit { By::Unit } else { By::Repository };
                Entry::Pattern(PathPattern { polarity: *polarity, by, glob: glob.clone() })
            }
            FilePattern::Role { polarity, role } => Entry::Role(*polarity, role.clone()),
        }
    }

    fn polarity(&self) -> Polarity {
        match self {
            Entry::Pattern(p) => p.polarity,
            Entry::Role(polarity, _) => *polarity,
        }
    }

    /// Whether it matches the repository path `path` in the unit at `dir`.
    fn matches(&self, places: &dyn Places, dir: &str, path: &str) -> bool {
        match self {
            Entry::Pattern(p) => places.vendored().hits(p.by, &p.glob, dir, path),
            Entry::Role(_, role) => places.has_role(path, role),
        }
    }

    /// Whether it matches `path`, outside the repository: only unit globs do, as written.
    fn matches_outside(&self, path: &str) -> bool {
        matches!(self, Entry::Pattern(p) if p.by == By::Unit && p.glob.is_match(path))
    }

    /// Its patterns as repository globs in the unit at `dir`, `!` before an exclusion: a role's effective patterns.
    fn globs(&self, facts: &ProjectFacts<'_>, dir: &str) -> Vec<String> {
        let bang = |exclude: bool| if exclude { "!" } else { "" };
        match self {
            Entry::Pattern(p) => {
                let glob = if p.by == By::Unit && !dir.is_empty() { p.glob.anchored(dir) } else { p.glob.clone() };
                vec![format!("{}{glob}", bang(p.polarity == Polarity::Exclude))]
            }
            Entry::Role(polarity, role) => {
                let patterns = facts.roles().get(role).into_iter().flat_map(|r| r.patterns());
                let neg = |p: Polarity| (*polarity == Polarity::Exclude) != (p == Polarity::Exclude);
                patterns.map(|p| format!("{}{}", bang(neg(p.pattern.polarity)), p.pattern.glob)).collect()
            }
        }
    }
}

/// The files a scope holds in the unit at `dir`.
#[derive(Debug, Clone)]
struct Held {
    dir: String,
    /// Its language's file names; any file without one.
    names: Option<Vec<PathPattern>>,
    /// Its entries; every file of the unit without them.
    entries: Option<Vec<Entry>>,
    /// With `unformatted`, what the formatter rules active in the unit hold: their files are out (04.132).
    formatted: Vec<Held>,
}

impl Held {
    fn contains(&self, places: &dyn Places, path: ScopePath<'_>) -> bool {
        let (path, outside) = match path {
            ScopePath::Repository(p) if places.unit_dir(p) != self.dir || crate::files::is_forges_own(p) => {
                return false;
            }
            ScopePath::Repository(p) => (p, false),
            ScopePath::Outside(p) => (p.trim_start_matches('/'), true),
        };
        // A language's globs say which names are its files, hidden names included; reaching the file is the
        // scope's job (03.15/03.16).
        let named = |names: &Vec<PathPattern>| list_matches(names, |p| p.polarity, |p| p.glob.is_match(name_of(path)));
        let hit = |e: &Entry| if outside { e.matches_outside(path) } else { e.matches(places, &self.dir, path) };
        self.names.as_ref().is_none_or(named)
            && self.entries.as_ref().is_none_or(|e| list_matches(e, Entry::polarity, hit))
            && !self.formatted.iter().any(|f| {
                f.contains(places, if outside { ScopePath::Outside(path) } else { ScopePath::Repository(path) })
            })
    }
}

/// A rule's scope in one unit (04.5–04.9), compiled.
#[derive(Debug, Clone)]
pub struct UnitScope<'c> {
    unit: UnitId,
    language: Option<&'c Language>,
    scratch: Scratch,
    held: Held,
}

impl<'c> UnitScope<'c> {
    pub(super) fn compile(scope: &'c Scope, unit: UnitId, dir: &str, catalog: &'c Catalog) -> UnitScope<'c> {
        let language = scope.language.as_ref().and_then(|l| catalog.ecosystems().languages.get(l));
        let entries = match &scope.files {
            ScopeFiles::All => None,
            ScopeFiles::Matching(patterns) => Some(patterns.entries().iter().map(Entry::of).collect()),
        };
        let names = language.map(|l| PathPattern::of(&l.files, By::Name));
        let held = Held { dir: dir.to_owned(), names, entries, formatted: Vec::new() };
        UnitScope { unit, language, scratch: scope.scratch, held }
    }

    /// Leaves out the files these formatter scopes hold (04.132).
    pub(crate) fn leave_formatted(&mut self, formatters: Vec<UnitScope<'c>>) {
        self.held.formatted = formatters.into_iter().map(|f| f.held).collect();
    }

    /// `scope` in `unit` (a catalogue's, 05.95; a rule's are compiled by the plan).
    pub fn of(scope: &'c Scope, unit: UnitId, facts: &ProjectFacts<'c>) -> UnitScope<'c> {
        UnitScope::compile(scope, unit, facts.units().get(unit).dir(), facts.catalog())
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
        self.held.contains(facts, path)
    }

    /// The first file of the unit the rule judges, the question it answers recorded (09.20): while that file is there
    /// no other changes the answer; without one, the unit's files of the language.
    pub(super) fn first_file(&self, facts: &ProjectFacts<'c>) -> Option<String> {
        let files = facts.units().get(self.unit).files();
        let mut paths = files.iter().filter_map(|rel| join(&self.held.dir, rel));
        let first = paths.find(|p| self.contains(facts, ScopePath::Repository(p)));
        match &first {
            Some(p) => {
                facts.files().contains(p);
            }
            None => {
                let names = self.held.names.clone().unwrap_or_else(|| PathPattern::named("*").into_iter().collect());
                facts.files().asked_files(&names, Some(&self.held.dir));
            }
        }
        first
    }

    /// The scope as the session plan's snapshot keeps it.
    pub fn saved(&self) -> SavedScope {
        SavedScope::of(&self.held)
    }

    /// What holds its files wherever its unit is, for a config several units share: its language's file names, and its
    /// entries at any depth (`**/…`), `!` before an exclusion. They may hold more files than it does, never fewer: an
    /// exclusion placed in a directory is left out, as it would reach another unit's files.
    pub fn at_any_depth(&self, facts: &ProjectFacts<'c>) -> (Vec<String>, Vec<String>) {
        let shown = |polarity: Polarity, p: &PathPattern| {
            let (anywhere, glob) = (p.by == By::Name || p.glob.as_str().starts_with("**/"), p.glob.as_str());
            let deep = if glob.starts_with("**/") { glob.to_owned() } else { format!("**/{glob}") };
            match polarity {
                Polarity::Include => Some(deep),
                Polarity::Exclude => anywhere.then(|| format!("!{deep}")),
            }
        };
        let of_role = |outer: Polarity, p: &PathPattern| {
            shown(if outer == p.polarity { Polarity::Include } else { Polarity::Exclude }, p)
        };
        let paths = self.held.entries.iter().flatten().flat_map(|e| match e {
            Entry::Pattern(p) => vec![shown(p.polarity, p)],
            Entry::Role(polarity, role) => {
                let patterns = facts.roles().get(role).into_iter().flat_map(|r| r.patterns());
                patterns.map(|p| of_role(*polarity, &p.pattern)).collect()
            }
        });
        let names = self.held.names.iter().flatten().filter_map(|p| shown(p.polarity, p)).collect();
        (names, paths.flatten().collect())
    }

    /// Its patterns as repository globs (`!` before an exclusion), roles expanded to their effective patterns and
    /// unit globs anchored at the unit: what a tool given the scope as arguments reads.
    pub fn globs(&self, facts: &ProjectFacts<'c>) -> Vec<String> {
        let dir = &self.held.dir;
        match &self.held.entries {
            None if dir.is_empty() => vec!["**".to_owned()],
            None => vec![format!("{dir}/**")],
            Some(entries) => entries.iter().flat_map(|e| e.globs(facts, dir)).collect(),
        }
    }
}

/// The files a scope holds in one unit, owned: its patterns as text, compiled when it is asked (09.20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedScope {
    dir: String,
    names: Option<Vec<String>>,
    /// Each entry: a pattern's text, or `@<role>` (`!@<role>` when it removes).
    entries: Option<Vec<String>>,
    formatted: Vec<SavedScope>,
}

impl SavedScope {
    fn of(held: &Held) -> SavedScope {
        let text = |e: &Entry| match e {
            Entry::Pattern(p) => p.to_string(),
            Entry::Role(Polarity::Include, role) => format!("@{role}"),
            Entry::Role(Polarity::Exclude, role) => format!("!@{role}"),
        };
        SavedScope {
            dir: held.dir.clone(),
            names: held.names.as_ref().map(|n| n.iter().map(ToString::to_string).collect()),
            entries: held.entries.as_ref().map(|e| e.iter().map(text).collect()),
            formatted: held.formatted.iter().map(SavedScope::of).collect(),
        }
    }

    fn held(&self) -> Option<Held> {
        let entry = |t: &String| {
            let (polarity, rest) =
                t.strip_prefix('!').map_or((Polarity::Include, t.as_str()), |rest| (Polarity::Exclude, rest));
            match rest.strip_prefix('@') {
                Some(role) => Some(Entry::Role(polarity, RoleName::parse(role).ok()?)),
                None => PathPattern::read(t).map(Entry::Pattern),
            }
        };
        let all = |e: &Vec<String>| e.iter().map(entry).collect::<Option<Vec<_>>>();
        Some(Held {
            dir: self.dir.clone(),
            names: self.names.as_ref().map(|n| PathPattern::read_all(n)).map_or(Some(None), |n| n.map(Some))?,
            entries: self.entries.as_ref().map(all).map_or(Some(None), |e| e.map(Some))?,
            formatted: self.formatted.iter().map(SavedScope::held).collect::<Option<_>>()?,
        })
    }

    /// Whether the scope holds the repository path `path`, as [`UnitScope::contains`] says it.
    pub fn contains(&self, places: &dyn Places, path: &str) -> bool {
        places.unit_dir(path) == self.dir
            && self.held().is_some_and(|h| h.contains(places, ScopePath::Repository(path)))
    }
}

/// The roles the include entries of `scope` name when it is made of roles only and none holds a file in `unit`
/// (04.7).
pub(super) fn empty_roles<'c>(scope: &'c Scope, unit: UnitId, facts: &ProjectFacts<'c>) -> Option<Vec<&'c RoleName>> {
    let ScopeFiles::Matching(patterns) = &scope.files else { return None };
    let mut roles = Vec::new();
    for e in patterns.entries() {
        match e {
            FilePattern::Glob { polarity: Polarity::Include, .. } => return None,
            FilePattern::Role { polarity: Polarity::Include, role } => roles.push(role),
            FilePattern::Glob { .. } | FilePattern::Role { .. } => {}
        }
    }
    let holds_file = |name: &&RoleName| facts.first_role_file(name, unit).is_some();
    (!roles.is_empty() && !roles.iter().any(holds_file)).then_some(roles)
}

//! A rule's scope in one unit (04.5–04.9), compiled: its patterns relative to the unit, its roles' files there.

use forge_core::glob::{Glob, Polarity, list_matches};
use forge_core::relpath::{join, name_of};
use forge_packs::Catalog;
use forge_packs::ids::RoleName;
use forge_packs::model::ecosystem::Language;
use forge_packs::model::file_set::EntryFiles;
use forge_packs::model::file_test::FileTest;
use forge_packs::model::items::{Scope, ScopeFiles};
use forge_packs::model::values::{FilePattern, FilePatterns};
use serde::{Deserialize, Serialize};

use crate::facts::ProjectFacts;
use crate::patterns::{By, PathPattern, Places};
use crate::units::UnitId;

/// A path a scope is asked about.
#[derive(Debug, Clone, Copy)]
pub enum ScopePath<'a> {
    /// A repository path.
    Repository(&'a str),
    /// An absolute path outside the repository (04.8).
    Outside(&'a str),
}

impl<'a> ScopePath<'a> {
    /// `path` as findings and changes name it: repository-relative, or absolute when outside the repository.
    pub fn of(path: &'a str) -> ScopePath<'a> {
        if std::path::Path::new(path).is_absolute() { ScopePath::Outside(path) } else { ScopePath::Repository(path) }
    }
}

/// The files a scope holds in the unit at `dir`.
#[derive(Debug, Clone)]
struct Held {
    dir: String,
    /// The file names of its language, and of the entry's it is narrowed to: a file has one of each.
    names: Vec<Vec<PathPattern>>,
    /// Its entries, and those of the entry it is narrowed to: a file is of each.
    entries: Vec<FilePatterns>,
    /// With `unformatted`, what the formatter rules active in the unit hold: their files are out (04.132).
    formatted: Vec<Held>,
}

impl Held {
    fn contains(&self, places: &dyn Places, path: ScopePath<'_>) -> bool {
        let (ScopePath::Repository(p) | ScopePath::Outside(p)) = path;
        if matches!(path, ScopePath::Repository(_))
            && (places.unit_dir(p) != self.dir || crate::files::is_forges_own(p))
        {
            return false;
        }
        // A language's globs say which names are its files, hidden names included; reaching the file is the
        // scope's job (03.15/03.16).
        let named = |names: &Vec<PathPattern>| list_matches(names, |n| n.polarity, |n| n.glob.is_match(name_of(p)));
        self.names.iter().all(named)
            && self.entries.iter().all(|list| places.holds(list, &self.dir, path))
            && !self.formatted.iter().any(|f| f.contains(places, path))
    }
}

/// A rule's scope in one unit (04.5–04.9), compiled.
#[derive(Debug, Clone)]
pub struct UnitScope<'c> {
    unit: UnitId,
    language: Option<&'c Language>,
    held: Held,
    /// What a file holds.
    holds: &'c FileTest,
}

impl<'c> UnitScope<'c> {
    pub(super) fn compile(scope: &'c Scope, unit: UnitId, dir: &str, catalog: &'c Catalog) -> UnitScope<'c> {
        let language = scope.language.as_ref().and_then(|l| catalog.ecosystems().languages.get(l));
        let entries = match &scope.files {
            ScopeFiles::All => Vec::new(),
            ScopeFiles::Matching(patterns) => vec![patterns.clone()],
        };
        let names = language.map(|l| PathPattern::of(&l.files, By::Name)).into_iter().collect();
        let held = Held { dir: dir.to_owned(), names, entries, formatted: Vec::new() };
        UnitScope { unit, language, held, holds: &scope.holds }
    }

    /// Leaves out the files these formatter scopes hold (04.132).
    pub(crate) fn leave_formatted(&mut self, formatters: Vec<UnitScope<'c>>) {
        self.held.formatted = formatters.into_iter().map(|f| f.held).collect();
    }

    /// The files of the scope an entry is about, by where they are.
    #[must_use]
    pub fn narrowed(&self, of: &EntryFiles, catalog: &Catalog) -> UnitScope<'c> {
        let mut scope = self.clone();
        let language = of.language.as_ref().and_then(|l| catalog.ecosystems().languages.get(l));
        scope.held.names.extend(language.map(|l| PathPattern::of(&l.files, By::Name)));
        scope.held.entries.extend(of.set.files.clone());
        scope
    }

    /// `scope` in `unit` (a catalogue's, 05.95; a rule's are compiled by the plan).
    pub fn of(scope: &'c Scope, unit: UnitId, facts: &ProjectFacts<'c>) -> UnitScope<'c> {
        UnitScope::compile(scope, unit, facts.units().get(unit).dir(), facts.catalog())
    }

    /// The language whose files it judges, if it names one.
    pub fn language(&self) -> Option<&'c Language> {
        self.language
    }

    /// Whether the rule judges `path` in this unit (04.5–04.8). A repository path must be one of this unit's.
    pub fn contains(&self, facts: &ProjectFacts<'c>, path: ScopePath<'_>) -> bool {
        let (ScopePath::Repository(p) | ScopePath::Outside(p)) = path;
        self.held.contains(facts, path) && self.held_by(facts, p, || facts.files().text(p).map(|t| t.to_string()))
    }

    /// Whether the `text` of `path` holds what the scope asks of its files (04.7); without a text, it does: a file that is
    /// not there any more is asked of the one it had, by who has it.
    pub fn held_by(&self, facts: &ProjectFacts<'c>, path: &str, text: impl FnOnce() -> Option<String>) -> bool {
        let format = || facts.catalog().engine().format_of(path).ok();
        self.holds.is_empty() || text().is_none_or(|text| self.holds.holds(&text, &|| format()?.parse(&text).ok()))
    }

    /// The first file of the unit the rule judges, the question it answers recorded (09.20): while that file is there
    /// no other changes the answer; without one, the unit's files of the language.
    pub fn first_file(&self, facts: &ProjectFacts<'c>) -> Option<String> {
        let files = facts.units().get(self.unit).files();
        let mut paths = files.iter().filter_map(|rel| join(&self.held.dir, rel));
        let first = paths.find(|p| self.contains(facts, ScopePath::Repository(p)));
        match &first {
            Some(p) => {
                facts.files().contains(p);
            }
            None => {
                let any = || PathPattern::named("*").into_iter().collect();
                let names = self.held.names.first().cloned().unwrap_or_else(any);
                facts.files().asked_files(&names, Some(&self.held.dir));
            }
        }
        first
    }

    /// The scope as the session plan's snapshot keeps it: by where its files are, whatever they hold.
    pub fn saved(&self) -> SavedScope {
        SavedScope::of(&self.held)
    }

    /// What holds its files wherever its unit is, for a config several units share: its language's file names, and its
    /// entries at any depth (`**/…`), `!` before an exclusion. They may hold more files than it does, never fewer: an
    /// exclusion placed in a directory is left out, as it would reach another unit's files.
    pub fn at_any_depth(&self, facts: &ProjectFacts<'c>) -> (Vec<String>, Vec<String>) {
        let shown = |polarity: Polarity, by: By, glob: &Glob| {
            let (anywhere, glob) = (by == By::Name || glob.as_str().starts_with("**/"), glob.as_str());
            let deep = if glob.starts_with("**/") { glob.to_owned() } else { format!("**/{glob}") };
            match polarity {
                Polarity::Include => Some(deep),
                Polarity::Exclude => anywhere.then(|| format!("!{deep}")),
            }
        };
        let of_role = |outer: Polarity, p: &PathPattern| {
            shown(if outer == p.polarity { Polarity::Include } else { Polarity::Exclude }, p.by, &p.glob)
        };
        let paths = self.held.entries.iter().flat_map(FilePatterns::entries).flat_map(|e| match e {
            FilePattern::Glob { polarity, glob, .. } => vec![shown(*polarity, By::Unit, glob)],
            // an exclusion of some of a role's files alone is left out too
            FilePattern::Role { polarity: Polarity::Exclude, within: Some(_), .. } => Vec::new(),
            FilePattern::Role { polarity, role, .. } => {
                let patterns = facts.roles().get(role).into_iter().flat_map(|r| r.patterns());
                patterns.map(|p| of_role(*polarity, &p.pattern)).collect()
            }
        });
        let names = self.held.names.iter().flatten().filter_map(|p| shown(p.polarity, p.by, &p.glob)).collect();
        (names, paths.flatten().collect())
    }
}

/// The files a scope holds in one unit, owned: its patterns as text, compiled when it is asked (09.20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedScope {
    dir: String,
    names: Vec<Vec<String>>,
    /// Each entry as written.
    entries: Vec<Vec<String>>,
    formatted: Vec<SavedScope>,
}

impl SavedScope {
    fn of(held: &Held) -> SavedScope {
        SavedScope {
            dir: held.dir.clone(),
            names: held.names.iter().map(|n| n.iter().map(ToString::to_string).collect()).collect(),
            entries: held.entries.iter().map(|e| e.patterns().collect()).collect(),
            formatted: held.formatted.iter().map(SavedScope::of).collect(),
        }
    }

    fn held(&self) -> Option<Held> {
        let list = |list: &Vec<String>| list.iter().cloned().map(FilePattern::try_from).collect::<Result<Vec<_>, _>>();
        let entries = self.entries.iter().map(list).collect::<Result<Vec<_>, _>>().ok()?;
        Some(Held {
            dir: self.dir.clone(),
            names: self.names.iter().map(|n| PathPattern::read_all(n)).collect::<Option<_>>()?,
            entries: entries.into_iter().map(FilePatterns::from).collect(),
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
            FilePattern::Role { polarity: Polarity::Include, role, .. } => roles.push(role),
            FilePattern::Glob { .. } | FilePattern::Role { .. } => {}
        }
    }
    let holds_file = |name: &&RoleName| facts.first_role_file(name, unit).is_some();
    (!roles.is_empty() && !roles.iter().any(holds_file)).then_some(roles)
}

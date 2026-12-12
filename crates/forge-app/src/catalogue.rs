//! Catalogues (spec 05 "Catalogues"): the active ones and their names, the entries in reach of a path, the text the
//! agent is given after an edit adds an entry, and `claude-forge use <catalogue> [<path>]`. The entries are read by
//! forge-check's `catalogue` module; this module picks the files and renders.

use std::collections::BTreeSet;

use forge_check::catalogue::{Entry, EntryReader, dir_of, in_reach, order};
use forge_model::{Audience, Plan, ProjectFacts, ScopePath, UnitId, UnitScope};
use forge_packs::model::items::Catalogue;

/// An active catalogue (05.94) and the name the agent uses for it (05.100).
pub(crate) struct ActiveCatalogue<'c> {
    pub(crate) catalogue: &'c Catalogue,
    pub(crate) name: String,
}

/// The plan's active catalogues, by id.
pub(crate) fn active<'c>(plan: &Plan<'_, 'c>) -> Vec<ActiveCatalogue<'c>> {
    let cats: Vec<&'c Catalogue> = plan
        .catalogues()
        .filter(|p| p.placement.at().is_some() && p.binding.audience() != Audience::Nobody)
        .map(|p| p.catalogue)
        .collect();
    cats.iter()
        .map(|c| {
            let unique = cats.iter().filter(|o| o.id.last() == c.id.last()).count() == 1;
            ActiveCatalogue { catalogue: c, name: if unique { c.id.last() } else { c.id.as_str() }.to_owned() }
        })
        .collect()
}

/// Where a catalogue is read: the project's facts and the units where the catalogue is active.
pub(crate) struct Here<'f, 'c> {
    pub(crate) facts: &'f ProjectFacts<'c>,
    pub(crate) active: &'f dyn Fn(UnitId) -> bool,
}

impl<'f, 'c> Here<'f, 'c> {
    /// The units where `catalogue` is active in `plan`.
    pub(crate) fn active_in(plan: &'f Plan<'_, 'c>, catalogue: &'c Catalogue) -> impl Fn(UnitId) -> bool + 'f {
        let at = plan.catalogues().find(|p| p.catalogue.id == catalogue.id).and_then(|p| p.placement.at());
        move |unit| at.is_some_and(|w| w.contains(unit))
    }

    /// The unit of a directory (`""`: the root).
    fn unit_of_dir(&self, dir: &str) -> UnitId {
        self.facts.units().of_path(&format!("{dir}/"))
    }

    /// The files of `catalogue`'s scope in the unit of `dir`, where it is active there; `also` are repository
    /// paths written since the facts were read (05.95).
    fn scope_files(&self, catalogue: &'c Catalogue, dir: &str, also: &[String]) -> Vec<String> {
        let unit = self.unit_of_dir(dir);
        if !(self.active)(unit) {
            return Vec::new();
        }
        let scope = UnitScope::of(&catalogue.scope, unit, self.facts);
        let u = self.facts.units().get(unit);
        let mut files: Vec<String> = u.files().iter().map(|f| u.path_of(f)).chain(also.iter().cloned()).collect();
        files.sort();
        files.dedup();
        files.retain(|p| scope.contains(self.facts, ScopePath::Repository(p)));
        files
    }

    /// The catalogue's entry reader for its language, or why there is none.
    fn reader(&self, catalogue: &Catalogue) -> Result<EntryReader, String> {
        let languages = &self.facts.catalog().ecosystems().languages;
        let grammar = catalogue
            .scope
            .language
            .as_ref()
            .and_then(|l| languages.get(l))
            .and_then(|l| l.grammar.as_deref())
            .ok_or_else(|| format!("{} has no grammar", catalogue.id))?;
        EntryReader::new(catalogue, grammar)
    }

    /// The entries of `catalogue` in reach of directory `dir`, nearest first (05.97, 05.98); `also` as
    /// [`Here::scope_files`]. A file that cannot be read is named in `Err`.
    pub(crate) fn listing(
        &self,
        catalogue: &'c Catalogue,
        dir: &str,
        also: &[String],
        read: Read<'_>,
    ) -> Result<Vec<Entry>, String> {
        let reader = self.reader(catalogue)?;
        let mut entries = Vec::new();
        for path in self.scope_files(catalogue, dir, also).into_iter().filter(|p| in_reach(catalogue.reach, dir, p)) {
            let text = read(&path).ok_or_else(|| format!("{path} could not be read"))?;
            entries.extend(reader.entries(&path, &text));
        }
        order(&mut entries, dir);
        Ok(entries)
    }

    /// Every entry of `catalogue` in the repository (05.105).
    pub(crate) fn count(&self, catalogue: &'c Catalogue, read: Read<'_>) -> Result<usize, String> {
        let reader = self.reader(catalogue)?;
        let mut n = 0;
        for unit in self.facts.units().all() {
            for path in self.scope_files(catalogue, unit.dir(), &[]) {
                let text = read(&path).ok_or_else(|| format!("{path} could not be read"))?;
                n += reader.entries(&path, &text).len();
            }
        }
        Ok(n)
    }

    /// Whether `catalogue`'s scope holds the repository path `path` where it is active.
    pub(crate) fn holds(&self, catalogue: &'c Catalogue, path: &str) -> bool {
        self.scope_files(catalogue, dir_of(path), &[path.to_owned()]).iter().any(|p| p == path)
    }

    /// The entries of `path` whose names its turn-base copy `before` (`None`: absent then) holds no entry of (05
    /// "Added entry").
    pub(crate) fn added(
        &self,
        catalogue: &'c Catalogue,
        path: &str,
        (now, before): (&str, Option<&str>),
    ) -> Result<Vec<Entry>, String> {
        let reader = self.reader(catalogue)?;
        let had: BTreeSet<String> =
            before.map(|b| reader.entries(path, b).into_iter().map(|e| e.name).collect()).unwrap_or_default();
        Ok(reader.entries(path, now).into_iter().filter(|e| !had.contains(&e.name)).collect())
    }
}

/// How the files are read: their content now, `None` when one cannot be read.
pub(crate) type Read<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The text the agent is given when an edit of `path` adds `added` (05.101): `None` when no other entry is in
/// reach. `cap` is the most entry lines shown.
pub(crate) fn given_text(
    cat: &ActiveCatalogue<'_>,
    path: &str,
    added: &[Entry],
    in_reach: &[Entry],
    cap: usize,
) -> Option<String> {
    let new: BTreeSet<(&str, &str)> = added.iter().map(|e| (e.path.as_str(), e.name.as_str())).collect();
    let others: Vec<&Entry> = in_reach.iter().filter(|e| !new.contains(&(e.path.as_str(), e.name.as_str()))).collect();
    if others.is_empty() || added.is_empty() {
        return None;
    }
    let names: Vec<&str> = added.iter().map(|e| e.name.as_str()).collect();
    let mut lines = vec![format!(
        "{path} adds {}. {} Already in reach of this file:",
        names.join(", "),
        cat.catalogue.description.trim_end()
    )];
    lines.extend(others.iter().take(cap).map(|e| e.line_text()));
    if others.len() > cap {
        let dir = dir_of(path);
        let at = if dir.is_empty() { "." } else { dir };
        lines.push(format!("({} more: claude-forge use {} {at})", others.len() - cap, cat.name));
    }
    Some(lines.join("\n"))
}

/// What `claude-forge use <catalogue> [<path>]` prints (05.99): its description, then each entry line in reach of
/// `dir`, or `(none yet)`.
pub(crate) fn use_text(cat: &ActiveCatalogue<'_>, entries: &[Entry]) -> String {
    let mut out = cat.catalogue.description.trim_end().to_owned();
    out.push('\n');
    if entries.is_empty() {
        out.push_str("(none yet)\n");
    }
    for e in entries {
        out.push_str(&e.line_text());
        out.push('\n');
    }
    out
}

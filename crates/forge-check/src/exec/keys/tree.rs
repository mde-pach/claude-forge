//! The files a `keys` enforcement reads: its places, and the tree now and at the change's base.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::Segments;
use forge_packs::model::keys::{KeySet, KeysFile};
use forge_packs::model::values::DataFormat;
use serde_json::Value;

use super::ops::Loaded;
use super::{Exec, Job};
use crate::change::Coverage;

/// A place of settings: a file (a glob or path relative to the unit), its format, the table holding the settings,
/// and whether it holds for `pick: first` without its table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) file: String,
    pub(super) format: Option<DataFormat>,
    pub(super) table: Option<Segments>,
    pub(super) always: bool,
}

impl Place {
    pub(super) fn of(f: &KeysFile) -> Place {
        Place { file: f.file.clone(), format: f.format, table: f.table.clone(), always: f.always.is_some() }
    }

    /// A path rather than a glob.
    pub(super) fn literal(&self) -> bool {
        !forge_core::glob::has_wildcard(&self.file)
    }

    pub(super) fn matches(&self, unit_relative: &str) -> bool {
        if self.literal() {
            return self.file == unit_relative;
        }
        Glob::new(&self.file, Dialect::FILES).is_ok_and(|g| g.is_match(unit_relative))
    }

    /// What `{table}` says: `tool.ruff.`, an INI file's `[pytest] ` (its section, the table's one key), or nothing.
    pub(super) fn shown(&self, format: DataFormat) -> String {
        match (&self.table, format) {
            (None, _) => String::new(),
            (Some(t), DataFormat::Ini) => format!("[{}] ", t.segments().concat()),
            (Some(t), _) => format!("{t}."),
        }
    }
}

/// The side of the change a file is read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Now,
    Base,
}

/// The files the assertions read: the tree now and at the change's base.
pub(super) struct Tree<'e> {
    pub(super) exec: &'e Exec<'e>,
    pub(super) job: &'e Job<'e>,
    /// The config-formats data, by file name or `*.<extension>`.
    pub(super) formats: BTreeMap<String, DataFormat>,
}

impl Tree<'_> {
    pub(super) fn whole(&self) -> bool {
        matches!(self.exec.coverage, Coverage::Whole(_))
    }

    /// A unit-relative path as the repository's.
    pub(super) fn repo(&self, unit_relative: &str) -> String {
        self.job.unit.repo_path(unit_relative)
    }

    pub(super) fn read(&self, side: Side, path: &str) -> Option<String> {
        match side {
            Side::Now => crate::change::text(&self.exec.root.join(path)),
            Side::Base => self.exec.coverage.text_at_base(self.exec.root, path),
        }
    }

    /// The files a glob place may match: the judged files and the unit's deleted ones; every file of the unit in
    /// the full report. Repository-relative.
    pub(super) fn candidates(&self) -> Vec<String> {
        match self.exec.coverage {
            Coverage::Whole(_) => self.job.unit.listing.iter().map(|f| self.repo(f)).collect(),
            Coverage::Change(c) => {
                let mut out: BTreeSet<String> = self.job.files.iter().cloned().collect();
                out.extend(c.deleted().filter(|p| self.in_unit(p)).cloned());
                out.into_iter().collect()
            }
        }
    }

    fn in_unit(&self, path: &str) -> bool {
        self.job.unit.dir.is_empty() || path.starts_with(&format!("{}/", self.job.unit.dir))
    }

    /// The format a file's name implies: the config-formats data by its name, else by `*.<extension>` (03.59).
    fn format_of(&self, path: &str) -> Option<DataFormat> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name.rsplit_once('.').map_or("", |x| x.1);
        self.formats.get(name).or_else(|| self.formats.get(&format!("*.{ext}"))).copied()
    }

    /// A file of `place` read on `side`; `path` repository-relative.
    pub(super) fn load(&self, side: Side, path: &str, place: &Place) -> Loaded {
        let format = place.format.or_else(|| self.format_of(path)).unwrap_or(DataFormat::Text);
        let text = self.read(side, path);
        let (doc, error) = match text.as_deref().map(|t| format.parse(t)) {
            None => (None, None),
            Some(Ok(v)) => {
                (Some(place.table.as_ref().map_or(Some(&v), |t| t.get(&v)).cloned().unwrap_or(Value::Null)), None)
            }
            Some(Err(e)) => (None, Some(e)),
        };
        Loaded { path: path.to_owned(), format, table: place.shown(format), text, doc, error }
    }

    /// A whole file (unit-relative) parsed on `side`, its format from its name.
    pub(super) fn document(&self, side: Side, unit_relative: &str) -> Option<Value> {
        self.document_at(side, &self.repo(unit_relative))
    }

    /// A whole file (repository-relative) parsed on `side`, its format from its name.
    fn document_at(&self, side: Side, path: &str) -> Option<Value> {
        self.format_of(path)?.parse(&self.read(side, path)?).ok()
    }

    /// The documents an `in-set` set reads on `side`: its file in each package of the unit's workspace (its project
    /// root and the root's members, spec 03), or the nearest one.
    pub(super) fn set_documents(&self, side: Side, set: &KeySet) -> Vec<Value> {
        if set.workspaces.is_none() {
            return self.enclosing_document(side, &set.file).into_iter().collect();
        }
        let in_package = |d: &String| if d.is_empty() { set.file.clone() } else { format!("{d}/{}", set.file) };
        self.job.unit.project.iter().map(in_package).filter_map(|f| self.document_at(side, &f)).collect()
    }

    /// A file (unit-relative) parsed on `side` from the nearest directory holding it: the unit's own, else each
    /// directory above it up to the repository root (an `in-set` set read in a workspace member, from its project).
    fn enclosing_document(&self, side: Side, unit_relative: &str) -> Option<Value> {
        let mut dir = self.job.unit.dir.clone();
        loop {
            let path = if dir.is_empty() { unit_relative.to_owned() } else { format!("{dir}/{unit_relative}") };
            if let Some(text) = self.read(side, &path) {
                return self.format_of(&path)?.parse(&text).ok();
            }
            if dir.is_empty() {
                return None;
            }
            dir = dir.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_owned());
        }
    }
}

/// Whether a file holds a place for `pick: first`: it is there, and has its table or `always`.
pub(super) fn holds(l: &Loaded, place: &Place) -> bool {
    l.text.is_some() && (place.always || place.table.is_none() || l.doc.as_ref().is_some_and(|d| !d.is_null()))
}

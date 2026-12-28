//! The files the checks of settings read, now and at the change's base.

use std::collections::BTreeSet;
use std::path::Path;

use forge_core::keypath::{KeyPath, Segments};
use forge_core::relpath::{join, upward};
use forge_packs::model::value_at::ValueAt;
use forge_packs::model::values::DataFormat;
use forge_tools::config::ProjectFiles;
use serde_json::Value;

use super::{Exec, Job, files};
use crate::change::Coverage;

/// The side of the change a file is read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Now,
    Base,
}

/// A file read on one side.
#[derive(Debug, Clone)]
pub(super) struct Loaded {
    /// Repository-relative.
    pub(super) path: String,
    pub(super) format: DataFormat,
    /// The table holding the settings.
    pub(super) table: Option<Segments>,
    pub(super) text: Option<String>,
    /// The settings (its table; `Null` when the table is absent); `None`: the file is absent or does not parse.
    pub(super) doc: Option<Value>,
    pub(super) error: Option<String>,
}

impl Loaded {
    /// What `{table}` says: `tool.ruff.`, an INI file's `[pytest] ` (its section, the table's one key: 04.50 refuses
    /// more at load), or nothing.
    pub(super) fn shown_table(&self) -> String {
        match (&self.table, self.format) {
            (None, _) => String::new(),
            (Some(t), DataFormat::Ini) => format!("[{}] ", t.segments().first().map_or("", String::as_str)),
            (Some(t), _) => format!("{t}."),
        }
    }
}

/// The files the checks read: the tree now and at the change's base.
pub(super) struct Tree<'e> {
    pub(super) exec: &'e Exec<'e>,
    pub(super) job: &'e Job<'e>,
    /// The same as the file sets read it.
    pub(super) files: files::Tree<'e>,
}

impl Tree<'_> {
    /// The repository's files on `side`.
    pub(super) fn side(&self, side: Side) -> SideFiles<'_> {
        SideFiles { root: self.exec.root, coverage: self.exec.coverage, side }
    }

    /// The text of the file at `path` on `side`.
    pub(super) fn read(&self, side: Side, path: &str) -> Option<String> {
        self.side(side).text(path)
    }

    /// The files a glob place may match: the judged files and the unit's deleted ones; every file of the unit in
    /// the full report. Repository-relative.
    pub(super) fn candidates(&self) -> Vec<String> {
        match self.exec.coverage {
            Coverage::Whole(_) => self.job.unit.listing.iter().map(|f| self.job.unit.repo_path(f)).collect(),
            Coverage::Change(c) => {
                let mut out: BTreeSet<String> = self.job.files.iter().cloned().collect();
                out.extend(c.deleted().filter(|p| self.in_unit(p)).cloned());
                out.into_iter().collect()
            }
        }
    }

    fn in_unit(&self, path: &str) -> bool {
        forge_core::relpath::under(&self.job.unit.dir, path)
    }

    /// The file at `path` (repository-relative), its settings at `table`, read on `side`.
    pub(super) fn load(&self, side: Side, path: &str, format: DataFormat, table: Option<&KeyPath>) -> Loaded {
        let text = self.read(side, path);
        let named = table.and_then(KeyPath::literal);
        let (table, doc, error) = match text.as_deref().map(|t| format.parse(t)) {
            None => (named, None, None),
            Some(Err(e)) => (named, None, Some(e)),
            Some(Ok(doc)) => match table.map(|key| key.matches(&doc).into_iter().next()) {
                None => (None, Some(doc), None),
                Some(None) => (named, Some(Value::Null), None),
                Some(Some(found)) => (Some(found.place), Some(found.value.clone()), None),
            },
        };
        Loaded { path: path.to_owned(), format, table, text, doc, error }
    }

    /// The documents a value is read in on `side`, each with its file (repository-relative): its file in each of its
    /// places, or the nearest one, in the unit's directory or above it.
    pub(super) fn documents(&self, side: Side, at: &ValueAt) -> Vec<(String, Value)> {
        let (file, dir) = (at.file.as_str(), self.job.unit.dir.as_str());
        let units = self.exec.engine.facts.units();
        let paths: Vec<String> = match &at.places {
            Some(places) => {
                let looked_in = units.of_dir(dir).map(|unit| units.in_places(places, unit)).unwrap_or_default();
                looked_in.into_iter().filter_map(|unit| join(units.get(unit).dir(), file)).collect()
            }
            None => {
                upward(dir, &[file]).map(|(_, _, path)| path).find(|p| self.side(side).is_file(p)).into_iter().collect()
            }
        };
        let read = |path: String| Some((at.format.parse(&self.read(side, &path)?).ok()?, path));
        paths.into_iter().filter_map(read).map(|(doc, path)| (path, doc)).collect()
    }
}

/// The repository's files on one side, as a tool's config locations ask them.
pub(super) struct SideFiles<'t> {
    pub(super) root: &'t Path,
    pub(super) coverage: &'t Coverage,
    pub(super) side: Side,
}

impl ProjectFiles for SideFiles<'_> {
    fn is_file(&self, path: &str) -> bool {
        self.text(path).is_some()
    }

    /// The text of a configuration as its tool reads it: through a symbolic link, unless the change made or changed
    /// the link (08.70).
    fn text(&self, path: &str) -> Option<String> {
        match self.side {
            Side::Now => forge_core::fs::read_lossy(&self.root.join(path)),
            Side::Base => self.coverage.text_at_base(self.root, path),
        }
    }
}

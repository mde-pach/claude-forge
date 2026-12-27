//! The files a `settings` enforcement reads, now and at the change's base.

use std::collections::BTreeSet;
use std::path::Path;

use forge_core::keypath::Segments;
use forge_packs::model::settings::ListedIn;
use forge_packs::model::values::DataFormat;
use forge_tools::config::ProjectFiles;
use serde_json::Value;

use super::{Exec, Job};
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
}

impl Tree<'_> {
    /// A unit-relative path as the repository's.
    pub(super) fn repo(&self, unit_relative: &str) -> String {
        self.job.unit.repo_path(unit_relative)
    }

    /// The repository's files on `side`.
    pub(super) fn files(&self, side: Side) -> SideFiles<'_> {
        SideFiles { root: self.exec.root, coverage: self.exec.coverage, side }
    }

    /// The text of the file at `path` on `side`.
    pub(super) fn read(&self, side: Side, path: &str) -> Option<String> {
        self.files(side).text(path)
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
        forge_core::relpath::under(&self.job.unit.dir, path)
    }

    /// The file at `path` (repository-relative), its settings at `table`, read on `side`.
    pub(super) fn load(&self, side: Side, path: &str, format: DataFormat, table: Option<&Segments>) -> Loaded {
        let text = self.read(side, path);
        let (doc, error) = match text.as_deref().map(|t| format.settings(t, table)) {
            None => (None, None),
            Some(Ok(settings)) => (Some(settings.unwrap_or(Value::Null)), None),
            Some(Err(e)) => (None, Some(e)),
        };
        Loaded { path: path.to_owned(), format, table: table.cloned(), text, doc, error }
    }

    /// A whole file (repository-relative) parsed on `side`.
    pub(super) fn document(&self, side: Side, path: &str, format: DataFormat) -> Option<Value> {
        format.parse(&self.read(side, path)?).ok()
    }

    /// The documents that list the names of `listed` on `side`: its file in each package of the unit's workspace (its
    /// project root and the root's members, spec 03), or the nearest one.
    pub(super) fn listing(&self, side: Side, listed: &ListedIn) -> Vec<Value> {
        let at = &listed.at;
        let file = |dir: &str| forge_core::relpath::join(dir, at.file.as_str());
        if listed.every_package {
            let files = self.job.unit.project.iter().filter_map(|dir: &String| file(dir));
            return files.filter_map(|f| self.document(side, &f, at.format)).collect();
        }
        // the nearest directory holding it: the unit's own, else each above it up to the repository root
        let texts = forge_core::relpath::ancestors(&self.job.unit.dir).filter_map(|dir| self.read(side, &file(dir)?));
        texts.take(1).filter_map(|text| at.format.parse(&text).ok()).collect()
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

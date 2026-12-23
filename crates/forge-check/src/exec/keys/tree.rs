//! The files a `keys` enforcement reads: its places, and the tree now and at the change's base.

use std::collections::BTreeSet;

use forge_core::keypath::Segments;
use forge_packs::model::keys::{KeySet, KeysFile, OtherFile};
use forge_packs::model::values::DataFormat;
use forge_tools::config::ProjectFiles;
use serde_json::Value;

use super::ops::Loaded;
use super::{Exec, Job};
use crate::change::Coverage;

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
}

impl Tree<'_> {
    pub(super) fn whole(&self) -> bool {
        matches!(self.exec.coverage, Coverage::Whole(_))
    }

    /// A unit-relative path as the repository's.
    pub(super) fn repo(&self, unit_relative: &str) -> String {
        self.job.unit.repo_path(unit_relative)
    }

    /// The text of a configuration as its tool reads it: through a symbolic link, unless the change made or changed
    /// the link (08.70).
    pub(super) fn read(&self, side: Side, path: &str) -> Option<String> {
        match side {
            Side::Now => forge_core::fs::read_lossy(&self.exec.root.join(path)),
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

    /// The documents an `in-set` set reads on `side`: its file in each package of the unit's workspace (its project
    /// root and the root's members, spec 03), or the nearest one.
    pub(super) fn set_documents(&self, side: Side, set: &KeySet) -> Vec<Value> {
        if !set.workspaces {
            return self.enclosing_document(side, &set.file).into_iter().collect();
        }
        let in_package = |d: &String| forge_core::relpath::join(d, &set.file.path);
        self.job
            .unit
            .project
            .iter()
            .filter_map(in_package)
            .filter_map(|f| self.document(side, &f, set.file.format))
            .collect()
    }

    /// A file (its path unit-relative) parsed on `side` from the nearest directory holding it: the unit's own, else each
    /// directory above it up to the repository root (an `in-set` set read in a workspace member, from its project).
    fn enclosing_document(&self, side: Side, file: &OtherFile) -> Option<Value> {
        forge_core::relpath::ancestors(&self.job.unit.dir).find_map(|dir| {
            let path = forge_core::relpath::join(dir, &file.path)?;
            let text = self.read(side, &path)?;
            Some(file.format.parse(&text).ok())
        })?
    }
}

/// The repository's files on one side, as a tool's config locations ask them.
pub(super) struct SideFiles<'t> {
    pub(super) tree: &'t Tree<'t>,
    pub(super) side: Side,
}

impl ProjectFiles for SideFiles<'_> {
    fn is_file(&self, path: &str) -> bool {
        self.text(path).is_some()
    }

    fn text(&self, path: &str) -> Option<String> {
        self.tree.read(self.side, path)
    }
}

/// Whether a file holds a place for `pick: first`: it is there, and has its table or `always`.
pub(super) fn holds(l: &Loaded, place: &KeysFile) -> bool {
    l.text.is_some() && (place.always || place.table.is_none() || l.doc.as_ref().is_some_and(|d| !d.is_null()))
}

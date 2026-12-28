//! A case repository's files: written, and what the previous case left removed; a policy's or a catalogue's case
//! project.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_project::packs::Catalog;
use forge_project::{Project, Repository};

use super::{Prepared, RuleCases};
use crate::context::Context;

/// Writes `files` under `dir` (repository-relative paths).
pub(super) fn write_files(dir: &Path, files: &BTreeMap<String, String>) -> std::io::Result<()> {
    for (rel, text) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // a file already holding the text is left as it is (a type service watching it sees no change)
        if std::fs::read(&p).is_ok_and(|b| b == text.as_bytes()) {
            continue;
        }
        std::fs::write(&p, text)?;
    }
    Ok(())
}

/// Marks each of `files`, written under `dir`, as git marks it: executable when it is one of `marked`, else not.
pub(super) fn mark_executable(
    dir: &Path,
    files: &BTreeMap<String, String>,
    marked: &BTreeSet<String>,
) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    for rel in files.keys() {
        let (path, mode) = (dir.join(rel), if marked.contains(rel) { 0o755 } else { 0o644 });
        if std::fs::metadata(&path)?.permissions().mode() & 0o777 != mode {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

/// A policy's or a catalogue's case (04.126, 05.106): its files written under `dir`, each executable (a case's file
/// stands for a program as well as a source), and the project of that directory over the test's catalog.
pub(super) fn case_project<'c>(
    ctx: &Context<'c>,
    catalog: &'c Catalog,
    dir: &Path,
    files: &BTreeMap<String, String>,
) -> Result<Project<'c>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_files(dir, files).map_err(|e| e.to_string())?;
    let written: BTreeSet<String> = files.keys().cloned().collect();
    mark_executable(dir, files, &written).map_err(|e| e.to_string())?;
    let written = written.into_iter().collect();
    Project::written_case(ctx.world, ctx.registry, catalog, dir, written).map_err(|e| e.to_string())
}

/// Removes what `dir` (at `rel` in the repository) holds but `next` does not write with the same text, and the
/// directories left empty; the top-level names `keep` names stay. Whether `dir` is left empty.
fn prune(dir: &Path, rel: &str, next: &BTreeMap<String, String>, keep: &dyn Fn(&str) -> bool) -> std::io::Result<bool> {
    let mut empty = true;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = forge_core::relpath::join(rel, &name).unwrap_or_else(|| name.clone());
        if rel.is_empty() && keep(&name) {
            empty = false;
            continue;
        }
        let p = entry.path();
        let meta = p.symlink_metadata()?;
        if meta.is_dir() {
            if prune(&p, &path, next, keep)? {
                std::fs::remove_dir(&p)?;
            } else {
                empty = false;
            }
        } else if meta.is_file() && next.get(&path).is_some_and(|t| std::fs::read(&p).is_ok_and(|b| b == t.as_bytes()))
        {
            empty = false;
        } else {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(empty)
}

impl RuleCases<'_> {
    /// Removes the previous case's files (all but `.git`, the linked environments, and the files `next` writes
    /// with the text they already hold) and its run state (all but the type services'). A file the next case writes
    /// unchanged is never removed and recreated: a type service watching it (a `tsconfig.json`) would lose its
    /// project (04.84: one type service serves all the cases).
    pub(super) fn clear(
        &self,
        repository: &Repository,
        case: &Prepared<'_>,
        next: &BTreeMap<String, String>,
    ) -> std::io::Result<()> {
        let keep = |name: &str| name == ".git" || case.installed.iter().any(|i| i.dir == name);
        prune(&repository.root, "", next, &keep)?;
        let repo_state = self.ctx.world.home.repo_state_dir(&repository.id);
        let entries = std::fs::read_dir(repo_state).into_iter().flatten().flatten();
        for entry in
            // the type service's files, its record's lock file (`.types…lock`) among them
            entries.filter(|e| {
                !e.file_name()
                    .to_string_lossy()
                    .trim_start_matches('.')
                    .starts_with(forge_core::world::home::TYPES_STEM)
            })
        {
            let p = entry.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
        Ok(())
    }
}

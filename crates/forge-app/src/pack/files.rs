//! A case repository's files: written, and what the previous case left removed.

use std::collections::BTreeMap;
use std::path::Path;

use super::{Prepared, RuleCases};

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

/// Removes what `dir` (at `rel` in the repository) holds but `next` does not write with the same text, and the
/// directories left empty; the top-level names `keep` names stay. Whether `dir` is left empty.
fn prune(dir: &Path, rel: &str, next: &BTreeMap<String, String>, keep: &dyn Fn(&str) -> bool) -> std::io::Result<bool> {
    let mut empty = true;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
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
        dir: &Path,
        case: &Prepared<'_>,
        next: &BTreeMap<String, String>,
    ) -> std::io::Result<()> {
        let keep = |name: &str| name == ".git" || case.installed.iter().any(|i| i.dir == name);
        prune(dir, "", next, &keep)?;
        let repo_state = self.ctx.world.home.repo_state_dir(&forge_core::world::home::RepoId::of_root(dir)?);
        let entries = std::fs::read_dir(repo_state).into_iter().flatten().flatten();
        for entry in
            // the type service's files, its record's lock file (`.types…lock`) among them
            entries.filter(|e| {
                !e.file_name().to_string_lossy().trim_start_matches('.').starts_with(forge_services::server::TYPES_STEM)
            })
        {
            let p = entry.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
        Ok(())
    }
}

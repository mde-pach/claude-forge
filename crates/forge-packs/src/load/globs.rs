//! Compiling glob lists and file-pattern lists, a refused entry named by its place.

use std::collections::BTreeSet;

use forge_core::glob::{Dialect, Polarity};

use crate::ids::RoleName;
use crate::issues::RefusedEntry;
use crate::model::values::{FilePattern, FilePatterns, GlobEntry, Globs};

fn globs<S: AsRef<str>>(patterns: &[S], dialect: Dialect) -> Result<Globs, RefusedEntry> {
    RefusedEntry::each(patterns, |p| GlobEntry::parse(p.as_ref(), dialect)).map(Globs::from_entries)
}

/// Globs matching repository files (atoms, roles, setups): `*` stays in a segment.
pub(crate) fn files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, RefusedEntry> {
    globs(patterns, Dialect::Files)
}

/// A language's `files` (03): globs of file names, so wildcards match a hidden name too (`*.yml` takes
/// `.gitlab-ci.yml`); reaching a hidden path stays the scope's job (03.16).
pub(crate) fn names<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, RefusedEntry> {
    globs(patterns, Dialect::Names)
}

/// A role's own globs: `part_of` is the only way roles compose, so a pattern never names a role (03.44).
pub(crate) fn role_files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, RefusedEntry> {
    let globs = files(patterns)?;
    match globs.entries().iter().position(|e| e.glob.as_str().starts_with('@')) {
        Some(index) => {
            let e = &globs.entries()[index];
            let bang = if e.polarity == Polarity::Exclude { "!" } else { "" };
            let why = format!(
                "{bang}{} names a role: a role's patterns never name another role; use part_of (03.44)",
                e.glob.as_str()
            );
            Err(RefusedEntry { index, why })
        }
        None => Ok(globs),
    }
}

/// A file-pattern list (rule scopes, `when_changed`, file sets, call matchers' `files`), its roles loaded.
pub(crate) fn patterns<S: AsRef<str>>(list: &[S], roles: &BTreeSet<RoleName>) -> Result<FilePatterns, RefusedEntry> {
    let patterns = FilePatterns::parse(list)?;
    loaded(&patterns, roles)?;
    Ok(patterns)
}

/// Refuses a list naming a role that is not loaded (02.55): every file-pattern list, wherever it was compiled.
pub(crate) fn loaded(patterns: &FilePatterns, roles: &BTreeSet<RoleName>) -> Result<(), RefusedEntry> {
    let missing = patterns.entries().iter().enumerate().find_map(|(index, e)| match e {
        FilePattern::Role { role, .. } if !roles.contains(role) => Some((index, role)),
        FilePattern::Role { .. } | FilePattern::Glob { .. } => None,
    });
    match missing {
        Some((index, role)) => Err(RefusedEntry { index, why: format!("no role {role} is loaded") }),
        None => Ok(()),
    }
}

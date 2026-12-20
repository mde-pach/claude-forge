//! Compiling glob lists and file-pattern lists.

use std::collections::BTreeSet;

use forge_core::glob::{Dialect, Polarity};

use crate::ids::RoleName;
use crate::model::values::{FilePatterns, Globs};

/// Globs matching repository files (atoms, roles, setups): `*` stays in a segment.
pub(crate) fn files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    Globs::new(patterns, Dialect::FILES).map_err(|e| e.to_string())
}

/// A language's `files` (03): globs of file names, so wildcards match a hidden name too (`*.yml` takes
/// `.gitlab-ci.yml`); reaching a hidden path stays the scope's job (03.16).
pub(crate) fn names<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    Globs::new(patterns, Dialect::NAMES).map_err(|e| e.to_string())
}

/// A role's own globs: `part_of` is the only way roles compose, so a pattern never names a role (03.44).
pub(crate) fn role_files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    let globs = files(patterns)?;
    match globs.entries().iter().find(|e| e.glob.as_str().starts_with('@')) {
        Some(e) => {
            let bang = if e.polarity == Polarity::Exclude { "!" } else { "" };
            Err(format!(
                "{bang}{} names a role: a role's patterns never name another role; use part_of (03.44)",
                e.glob.as_str()
            ))
        }
        None => Ok(globs),
    }
}

/// A file-pattern list (rule scopes, `when_changed`, file sets, call matchers' `files`), its roles loaded.
pub(crate) fn patterns<S: AsRef<str>>(list: &[S], roles: &BTreeSet<RoleName>) -> Result<FilePatterns, String> {
    let patterns = FilePatterns::parse(list)?;
    loaded(&patterns, roles)?;
    Ok(patterns)
}

/// Refuses a list naming a role that is not loaded (02.55): every file-pattern list, wherever it was compiled.
pub(crate) fn loaded(patterns: &FilePatterns, roles: &BTreeSet<RoleName>) -> Result<(), String> {
    match patterns.roles().find(|r| !roles.contains(*r)) {
        Some(role) => Err(format!("no role {role} is loaded")),
        None => Ok(()),
    }
}

//! Compiling glob lists and file-pattern lists.

use std::collections::BTreeSet;

use forge_core::glob::{Dialect, Glob};

use crate::ids::RoleName;
use crate::model::values::{Anchor, FilePattern, FilePatterns, GlobEntry, Globs, Polarity};

fn split(p: &str) -> (Polarity, &str) {
    match p.strip_prefix('!') {
        Some(rest) => (Polarity::Exclude, rest),
        None => (Polarity::Include, p),
    }
}

fn globs_in<S: AsRef<str>>(patterns: &[S], dialect: Dialect) -> Result<Globs, String> {
    let mut entries = Vec::new();
    for p in patterns {
        let (polarity, text) = split(p.as_ref());
        let glob = Glob::new(text, dialect).map_err(|e| e.to_string())?;
        entries.push(GlobEntry { polarity, glob });
    }
    Ok(Globs::from_entries(entries))
}

/// Globs matching repository files (atoms, roles, setups): `*` stays in a segment.
pub(crate) fn files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    globs_in(patterns, Dialect::FILES)
}

/// A language's `files` (03): globs of file names, so wildcards match a hidden name too (`*.yml` takes
/// `.gitlab-ci.yml`); reaching a hidden path stays the scope's job (03.16).
pub(crate) fn names<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    globs_in(patterns, Dialect { hidden: forge_core::glob::Hidden::Matched })
}

/// A role's own globs: `part_of` is the only way roles compose, so a pattern never names a role (03.44).
pub(crate) fn role_files<S: AsRef<str>>(patterns: &[S]) -> Result<Globs, String> {
    if let Some(p) = patterns.iter().map(AsRef::as_ref).find(|p| split(p).1.starts_with('@')) {
        return Err(format!("{p} names a role: a role's patterns never name another role; use part_of (03.44)"));
    }
    files(patterns)
}

/// A file-pattern list (rule scopes, `when_changed`, file sets): globs in the scope dialect, `/`-anchored globs,
/// `@role` entries naming a known role.
pub(crate) fn patterns<S: AsRef<str>>(list: &[S], roles: &BTreeSet<RoleName>) -> Result<FilePatterns, String> {
    let mut entries = Vec::new();
    for p in list {
        let (polarity, text) = split(p.as_ref());
        if let Some(name) = text.strip_prefix('@') {
            let role = RoleName::parse(name).map_err(|e| e.to_string())?;
            if !roles.contains(&role) {
                return Err(format!("no role {role} is loaded"));
            }
            entries.push(FilePattern::Role { polarity, role });
            continue;
        }
        let (anchor, text) = match text.strip_prefix('/') {
            Some(rest) => (Anchor::Repository, rest),
            None => (Anchor::Unit, text),
        };
        let glob = Glob::new(text, Dialect::FILES).map_err(|e| e.to_string())?;
        entries.push(FilePattern::Glob { polarity, anchor, glob });
    }
    Ok(FilePatterns::from_entries(entries))
}

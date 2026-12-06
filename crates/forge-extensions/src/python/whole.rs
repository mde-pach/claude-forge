//! What the whole-project checks of the `python` packs share (`condor`, `import-linter`): the unit's files of a
//! kind, a copy of the tree as it was at the base, and which of a whole-project tool's findings the change caused.
//!
//! A whole-project tool reports on the whole tree, so the extension keeps what the change touched or caused and
//! answers `attribution: self` (spec 08.48):
//!
//! - A finding counts when it is in a file the change touched, old or new, or about one (an import chain's modules).
//! - Elsewhere, a finding counts when the change caused it: a second run on the tree as it was at the base, and as
//!   many of each finding count as there are more of them now (matched by their file and [`Located::key`], never by
//!   line, which edits above it move). What is left of the base in a file the change deleted or renamed is matched
//!   by key alone, so moved code does not bring its findings along.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::support::text::dir_of;
use crate::support::{Call, ExtError};

/// One finding of a whole-project tool, as attribution sees it.
pub(super) trait Located {
    /// The file it is reported in (`""`: none).
    fn path(&self) -> &str;
    /// The other files it is about.
    fn about(&self) -> Vec<&str> {
        Vec::new()
    }
    /// What identifies it in two runs, besides its file: never a line number.
    fn key(&self) -> String;
    /// Its line (0: none), for the order of the findings.
    fn line(&self) -> u32;
}

/// Whether a finding is in or about a file `changed` says the change touched.
pub(super) fn touches<T: Located>(f: &T, changed: &dyn Fn(&str) -> bool) -> bool {
    changed(f.path()) || f.about().into_iter().any(changed)
}

/// The findings of `now` that count (module docs): every one in or about a touched file, and of the others those
/// the base run (`base`) does not have. `gone`: the change deleted the file.
pub(super) fn counted<T: Located + Clone>(
    now: &[T],
    base: &[T],
    changed: &dyn Fn(&str) -> bool,
    gone: &dyn Fn(&str) -> bool,
) -> Vec<T> {
    let mut base_n: BTreeMap<(String, String), usize> = BTreeMap::new();
    for b in base.iter().filter(|b| !touches(*b, changed)) {
        *base_n.entry((b.path().to_owned(), b.key())).or_default() += 1;
    }
    let mut groups: BTreeMap<(String, String), Vec<&T>> = BTreeMap::new();
    let mut out: Vec<T> = Vec::new();
    for h in now {
        if touches(h, changed) {
            out.push(h.clone());
        } else {
            groups.entry((h.path().to_owned(), h.key())).or_default().push(h);
        }
    }
    let mut elsewhere: Vec<&T> = Vec::new();
    for (key, mut hs) in groups {
        let had = base_n.get(&key).copied().unwrap_or(0);
        if hs.len() <= had {
            if let Some(n) = base_n.get_mut(&key) {
                *n -= hs.len();
            }
            continue;
        }
        base_n.remove(&key);
        hs.sort_by_key(|h| h.line());
        let n = hs.len() - had;
        elsewhere.extend(hs.into_iter().take(n));
    }
    // moved code: what is left of the base in files the change deleted or renamed
    let mut moved: BTreeMap<String, usize> = BTreeMap::new();
    for ((path, key), n) in &base_n {
        if *n > 0 && gone(path) {
            *moved.entry(key.clone()).or_default() += n;
        }
    }
    for h in elsewhere {
        if let Some(n) = moved.get_mut(&h.key()).filter(|n| **n > 0) {
            *n -= 1;
            continue;
        }
        out.push(h.clone());
    }
    out.sort_by(|a, b| (a.path(), a.line()).cmp(&(b.path(), b.line())));
    out
}

/// The directories holding the files of `roles` (each role's files collapsed to their top-most directories), to
/// leave out of a walk or a tool's scan.
pub(super) fn role_dirs(call: &Call<'_>, roles: &[String]) -> Result<Vec<String>, ExtError> {
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    for r in roles {
        for f in call.role(r)? {
            dirs.insert(dir_of(f).to_owned());
        }
    }
    let all: Vec<String> = dirs.into_iter().filter(|d| !d.is_empty()).collect();
    Ok(all.iter().filter(|d| !all.iter().any(|o| o != *d && d.starts_with(&format!("{o}/")))).cloned().collect())
}

/// The unit's files that `keep` takes, by path ([`crate::support::walk`]), the directories of `skip` left out.
pub(super) fn walk(call: &Call<'_>, skip: &[String], keep: fn(&str) -> bool) -> Result<Vec<String>, ExtError> {
    crate::support::walk::walk(call.unit(), skip, keep)
}

/// Writes under `dest` the tree as it was at the base: each of `files` (the unit's now) as the base had it (a
/// changed file's base copy; an added one left out), plus the files of the base the change deleted that `keep`
/// takes.
pub(super) fn base_tree(
    call: &Call<'_>,
    dest: &Path,
    files: &[String],
    keep: fn(&str) -> bool,
) -> Result<(), ExtError> {
    let deleted = call.change().map(|c| c.deleted.as_slice()).unwrap_or_default();
    for f in files.iter().chain(deleted.iter().filter(|f| keep(f))) {
        if let Some(text) = call.before(f)? {
            let path = dest.join(f);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|source| ExtError::Write { path: parent.to_path_buf(), source })?;
            }
            std::fs::write(&path, text).map_err(|source| ExtError::Write { path: path.clone(), source })?;
        }
    }
    Ok(())
}

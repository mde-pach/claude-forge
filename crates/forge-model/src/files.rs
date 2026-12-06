//! Repository files (spec 03): the one list of files every site matches, the one glob reach rule, and the one
//! place file content is read during planning.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use forge_core::glob::Glob;

use crate::ports::ReadFile;

/// The directories whose files are Forge's, git's or Claude Code's own, never the project's (03.52).
const NEVER_SOURCES: [&str; 3] = [".forge", ".git", ".claude"];

/// Whether `path` (repository-relative) is under a `.forge/`, `.git/` or `.claude/` directory at any depth: never a
/// project source, never part of a change, never collected after an edit (03.52, 08.5, 08.30, 09.57).
pub fn is_forges_own(path: &str) -> bool {
    path.split('/').rev().skip(1).any(|dir| NEVER_SOURCES.contains(&dir))
}

/// The most bytes a `content` atom reads of a file (spec 03 Formats).
pub(crate) const CONTENT_LIMIT: usize = 1 << 20;

/// The repository's files, read once per command: tracked files and untracked files git does not ignore (03.14),
/// with what was read of them.
pub struct RepoFiles {
    paths: Vec<String>,
    set: HashSet<String>,
    reader: Box<dyn ReadFile>,
    texts: Mutex<HashMap<String, Option<Arc<str>>>>,
    vendored: BTreeSet<String>,
}

impl std::fmt::Debug for RepoFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepoFiles").field("files", &self.paths.len()).field("vendored", &self.vendored).finish()
    }
}

impl RepoFiles {
    /// The files `paths` (repository-relative, `/`-separated, as git lists them), read through `reader`. What is
    /// [`is_forges_own`] is never a repository file, whatever lists it (03.52).
    pub fn new(paths: Vec<String>, reader: Box<dyn ReadFile>) -> RepoFiles {
        let mut paths: Vec<String> = paths.into_iter().filter(|p| !p.is_empty() && !is_forges_own(p)).collect();
        paths.sort();
        paths.dedup();
        let set = paths.iter().cloned().collect();
        RepoFiles { paths, set, reader, texts: Mutex::new(HashMap::new()), vendored: BTreeSet::new() }
    }

    /// Every file, sorted.
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    /// Whether `path` is a repository file.
    pub fn contains(&self, path: &str) -> bool {
        self.set.contains(path)
    }

    /// The vendored directories (03.15): directories a path inside which matches a role marked `vendored`.
    pub fn vendored(&self) -> &BTreeSet<String> {
        &self.vendored
    }

    pub(crate) fn set_vendored(&mut self, vendored: BTreeSet<String>) {
        self.vendored = vendored;
    }

    /// Whether `dir` (repository-relative) is a vendored directory.
    pub fn is_vendored(&self, dir: &str) -> bool {
        self.vendored.contains(dir)
    }

    /// The text of a file (lossy UTF-8), read once; `None` when it cannot be read. A path that is not a repository
    /// file is read too: a manifest named without wildcards is read from disk (spec 03).
    pub fn text(&self, path: &str) -> Option<Arc<str>> {
        let mut texts = self.texts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(t) = texts.get(path) {
            return t.clone();
        }
        let t: Option<Arc<str>> = self.reader.read(path).map(|b| Arc::from(String::from_utf8_lossy(&b).as_ref()));
        texts.insert(path.to_owned(), t.clone());
        t
    }

    /// Whether `glob`, as written, reaches the repository path `path` under the vendored rule (03.15, 03.16): each
    /// vendored directory on the path is named literally by a segment of the glob. Hidden segments are the glob
    /// dialect's (forge-core's `Hidden::Skipped`).
    pub fn reaches(&self, glob: &str, path: &str) -> bool {
        if self.vendored.is_empty() {
            return true;
        }
        let named: Vec<&str> = glob.split('/').collect();
        let mut dir = String::new();
        let mut segments = path.split('/').peekable();
        while let Some(seg) = segments.next() {
            if segments.peek().is_none() {
                break;
            }
            if !dir.is_empty() {
                dir.push('/');
            }
            dir.push_str(seg);
            if self.vendored.contains(&dir) && !named.contains(&seg) {
                return false;
            }
        }
        true
    }

    /// Whether `glob` matches `rel` (a path relative to `base`, a unit's directory) and reaches it: a glob ending in
    /// `/` matches a directory holding the file (spec 03 Formats).
    pub(crate) fn hits(&self, glob: &Glob, base: &str, rel: &str) -> bool {
        let pattern = glob.as_str();
        glob.matches_dir_of(rel) && self.reaches(pattern, &join(base, rel))
    }
}

/// `base/rel`, or `rel` when `base` is the root.
pub(crate) fn join(base: &str, rel: &str) -> String {
    if base.is_empty() {
        rel.to_owned()
    } else if rel.is_empty() {
        base.to_owned()
    } else {
        format!("{base}/{rel}")
    }
}

/// The directory of a path (`""` at the root).
pub(crate) fn dirname(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

//! Repository files (spec 03): the one list of files every site matches, the one glob reach rule, and the one
//! place file content is read during planning.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use forge_core::glob::Glob;
use forge_core::hash::Sha256Hex;
use forge_packs::model::values::Pattern;

use crate::memory::{KeptRoles, LineAnswer, Memory, Trace};
use crate::ports::{ReadFile, RepoMemory};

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
    memory: Option<Mutex<Memory>>,
    trace: Mutex<Trace>,
}

impl Drop for RepoFiles {
    fn drop(&mut self) {
        if let Some(memory) = &self.memory {
            let set = &self.set;
            // Keeping the memory is best effort: one not written costs the next command a read.
            let _ = memory.lock().unwrap_or_else(std::sync::PoisonError::into_inner).write(&|p| set.contains(p));
        }
    }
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
        RepoFiles {
            paths,
            set,
            reader,
            texts: Mutex::new(HashMap::new()),
            vendored: BTreeSet::new(),
            memory: None,
            trace: Mutex::new(Trace::default()),
        }
    }

    /// These files with what `memory` kept of them (03.65): answers stand while a file's identity holds, and what
    /// this command observes is kept when it ends.
    #[must_use]
    pub fn with_memory(mut self, memory: Box<dyn RepoMemory>) -> RepoFiles {
        self.memory = Some(Mutex::new(Memory::recall(memory)));
        self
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
    /// file is read too: a manifest named without wildcards is read from disk (spec 03). The read is part of this
    /// command's [`Trace`].
    pub fn text(&self, path: &str) -> Option<Arc<str>> {
        let text = self.read_text(path);
        let hash = self.hash_of(path, text.as_deref());
        self.trace().reads.insert(path.to_owned(), hash);
        text
    }

    /// The first line of `path`'s text that `pattern` matches (03.65): the kept answer while the file's identity
    /// holds, else read; a file larger than the content limit is unreadable. The answer is part of this command's
    /// [`Trace`].
    pub fn first_line(&self, path: &str, pattern: &Pattern) -> LineAnswer {
        let source = pattern.as_str();
        let text = || self.read_text(path);
        let kept = self.memory().and_then(|mut m| m.line(path, source, self.reader.as_ref(), &text));
        let answer = kept.unwrap_or_else(|| {
            let answer = match self.read_text(path).filter(|t| t.len() <= CONTENT_LIMIT) {
                None => LineAnswer::Unreadable,
                Some(t) => {
                    t.lines().position(|l| pattern.is_match(l)).map_or(LineAnswer::None, |i| LineAnswer::At(i + 1))
                }
            };
            if let Some(mut m) = self.memory() {
                m.keep_line(path, source, answer);
            }
            answer
        });
        self.trace().lines.entry(source.to_owned()).or_default().insert(path.to_owned(), answer);
        answer
    }

    /// What this command has read of the files so far, with what it found.
    pub fn observed(&self) -> Trace {
        self.trace().clone()
    }

    /// Whether every answer of `trace` is still what the files give (09.20): each file read whole has the same
    /// hash, each pattern the same answer in each file it asked. Only files whose identity changed are read.
    pub fn still(&self, trace: &Trace) -> bool {
        let reads = trace.reads.iter().all(|(path, hash)| self.hash_of(path, None).as_ref() == hash.as_ref());
        reads
            && trace.lines.iter().all(|(source, files)| {
                Pattern::new(source)
                    .is_ok_and(|p| files.iter().all(|(path, answer)| self.first_line(path, &p) == *answer))
            })
    }

    /// The files' roles kept under `key`.
    pub(crate) fn kept_roles(&self, key: &str) -> Option<KeptRoles> {
        self.memory().and_then(|m| m.roles(key).cloned())
    }

    /// Keeps the files' roles.
    pub(crate) fn keep_roles(&self, roles: KeptRoles) {
        if let Some(mut m) = self.memory() {
            m.keep_roles(roles);
        }
    }

    /// The hash of `path`'s text: kept while its identity holds, else of `text` (read when not given).
    fn hash_of(&self, path: &str, text: Option<&str>) -> Option<String> {
        let read = || self.read_text(path);
        if let Some(h) = self.memory().and_then(|mut m| m.hash(path, self.reader.as_ref(), &read)) {
            return Some(h);
        }
        match text {
            Some(t) => Some(Sha256Hex::of_bytes(t.as_bytes()).as_str().to_owned()),
            None => read().map(|t| Sha256Hex::of_bytes(t.as_bytes()).as_str().to_owned()),
        }
    }

    fn memory(&self) -> Option<std::sync::MutexGuard<'_, Memory>> {
        self.memory.as_ref().map(|m| m.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    fn trace(&self) -> std::sync::MutexGuard<'_, Trace> {
        self.trace.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The text of a file, read once per command.
    fn read_text(&self, path: &str) -> Option<Arc<str>> {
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
        // Each directory of the path, as a prefix of it: no allocation on the path every glob of every file takes.
        path.match_indices('/').all(|(end, _)| {
            let dir = &path[..end];
            let seg = &dir[dir.rfind('/').map_or(0, |i| i + 1)..];
            !self.vendored.contains(dir) || glob.split('/').any(|g| g == seg)
        })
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

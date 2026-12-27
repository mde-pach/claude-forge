//! Repository files (spec 03): the one list of files every site matches, and the one place file content is read during
//! planning. Every question asked of them (a path, a pattern list, a file's text) is recorded as it is answered, so
//! what was computed from the answers holds while they are the same (09.20, [`Answers`]).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use forge_core::fs::Identity;
use forge_core::glob::{Dialect, Glob, Polarity};
use forge_core::hash::Sha256Hex;
use forge_core::world::home::Home;
use forge_packs::model::values::{DataFormat, Pattern};
use serde_json::Value;

use crate::memory::{KeptRoles, LineAnswer, Memory};
use crate::patterns::{By, PathPattern, PathRules, Vendored, holds};
use crate::ports::ReadFile;
use crate::questions::{Answers, Asked, Of, Walk, dirs_of, whole};

/// The directories whose files are Forge's, git's or Claude Code's own, never the project's (03.52).
const NEVER_SOURCES: [&str; 3] = [".forge", ".git", ".claude"];

/// Whether `path` (repository-relative) is under a `.forge/`, `.git/` or `.claude/` directory at any depth: never a
/// project source, never part of a change, never collected after an edit (03.52, 08.5, 08.30, 09.57).
pub fn is_forges_own(path: &str) -> bool {
    path.split('/').rev().skip(1).any(|dir| NEVER_SOURCES.contains(&dir))
}

/// The most bytes a `content` atom reads of a file (spec 03 Formats).
const CONTENT_LIMIT: usize = 1 << 20;

/// The first line of `text` that `pattern` matches; a text over the content limit is not read.
pub(crate) fn first_line_of(text: &str, pattern: &Pattern) -> LineAnswer {
    if text.len() > CONTENT_LIMIT {
        return LineAnswer::Unreadable;
    }
    text.lines().position(|l| pattern.is_match(l)).map_or(LineAnswer::None, |i| LineAnswer::At(i + 1))
}

/// Something read that could not be used, said under the facts (03.72; an error only at a strict root manifest).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FactNote {
    /// The repository path of the file.
    pub file: String,
    /// What went wrong.
    pub message: String,
}

/// A file's text (`None`: it could not be read), with the identity it had before it was read: a change made while it is
/// read shows as another identity.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReadText {
    pub(crate) id: Option<Identity>,
    pub(crate) text: Option<Arc<str>>,
}

/// The repository's files, read once per command: tracked files and untracked files git does not ignore (03.14),
/// with what was read of them.
pub struct RepoFiles {
    paths: Vec<String>,
    set: HashSet<String>,
    /// The directories of the inner repositories (08.5), sorted.
    inner: Vec<String>,
    /// The files the index holds as symbolic links.
    links: HashSet<String>,
    /// The files the index does not hold as the working tree does.
    unstaged: HashSet<String>,
    reader: Box<dyn ReadFile>,
    texts: Mutex<HashMap<String, ReadText>>,
    /// The vendored directories; `None` until the roles that say them are computed.
    vendored: Option<Vendored>,
    memory: Option<Mutex<Memory>>,
    asked: Mutex<Asked>,
    unread: Mutex<BTreeSet<FactNote>>,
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

struct NoFiles;

impl ReadFile for NoFiles {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
}

impl RepoFiles {
    /// The files of no repository (02.17).
    pub fn none() -> RepoFiles {
        RepoFiles::new(Vec::new(), Box::new(NoFiles))
    }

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
            inner: Vec::new(),
            links: HashSet::new(),
            unstaged: HashSet::new(),
            reader,
            texts: Mutex::new(HashMap::new()),
            vendored: None,
            memory: None,
            asked: Mutex::new(Asked::default()),
            unread: Mutex::new(BTreeSet::new()),
        }
    }

    /// These files with the directories of the inner repositories: a submodule or a nested repository holds no file of
    /// this one (08.5).
    #[must_use]
    pub fn with_inner(mut self, mut inner: Vec<String>) -> RepoFiles {
        inner.sort();
        self.inner = inner;
        self
    }

    /// These files, `links` of them symbolic links in the index, which does not hold the `unstaged` ones as they are.
    #[must_use]
    pub fn with_links(mut self, links: Vec<String>, unstaged: Vec<String>) -> RepoFiles {
        self.links = links.into_iter().collect();
        self.unstaged = unstaged.into_iter().collect();
        self
    }

    /// Whether the file `path` is a symbolic link: a program is given none (08.70). The index says it of a file it
    /// holds as it is; the disk of any other, when it is asked. Not a recorded question: only a run asks it, and
    /// nothing computed from the files rests on it.
    pub fn is_link(&self, path: &str) -> bool {
        if self.set.contains(path) && !self.unstaged.contains(path) {
            self.links.contains(path)
        } else {
            self.reader.is_link(path)
        }
    }

    /// These files with what the state file `path` of `home` keeps of them (03.65): answers stand while a file's identity holds, and what
    /// this command observes is kept when it ends.
    #[must_use]
    pub fn with_memory(mut self, home: &Home, path: PathBuf) -> RepoFiles {
        self.memory = Some(Mutex::new(Memory::recall(home, path)));
        self
    }

    /// Every file, sorted. Not a recorded question: what a computation takes from the list it asks with
    /// [`RepoFiles::matching`] and the questions beside it.
    pub(crate) fn paths(&self) -> &[String] {
        &self.paths
    }

    /// Whether `path` is a repository file (recorded).
    pub fn contains(&self, path: &str) -> bool {
        let listed = self.set.contains(path);
        self.asked().given.listed.insert(path.to_owned(), listed);
        listed
    }

    /// The directories of the inner repositories, sorted (recorded).
    pub(crate) fn inner(&self) -> &[String] {
        self.asked().given.inner = Some(self.inner.clone());
        &self.inner
    }

    /// Whether `path` is a file on disk, listed or not (recorded).
    pub fn on_disk(&self, path: &str) -> bool {
        let there = self.reader.exists(path);
        self.asked().given.on_disk.insert(path.to_owned(), there);
        there
    }

    /// Whether git ignores `path`, a file being there or not (03.14). Not a recorded question: only a run asks it.
    pub(crate) fn ignores(&self, path: &str) -> bool {
        self.reader.ignores(path)
    }

    /// The files `patterns` hold, matched from the repository root, sorted (recorded).
    pub(crate) fn matching(&self, patterns: &[PathPattern]) -> Vec<&str> {
        self.ask(Of::Files, patterns, None);
        self.paths.iter().map(String::as_str).filter(|p| holds(patterns, self.vendored(), "", p)).collect()
    }

    /// Records the question of which files `patterns` hold in the unit at `unit` (everywhere when `None`), its answer
    /// found by the caller.
    pub(crate) fn asked_files(&self, patterns: &[PathPattern], unit: Option<&str>) {
        self.ask(Of::Files, patterns, unit);
    }

    /// Records the question of which directories holding a file `patterns` match as paths.
    pub(crate) fn asked_dirs(&self, patterns: &[PathPattern]) {
        self.ask(Of::Dirs, patterns, None);
    }

    /// The topmost directories any path inside which `patterns` hold (recorded).
    pub(crate) fn whole_dirs(&self, patterns: &[PathPattern]) -> Vec<String> {
        self.ask(Of::Whole, patterns, None);
        whole(patterns, dirs_of(self.paths.iter().map(String::as_str)))
    }

    /// Whether a file is under the directory `dir` (recorded).
    pub(crate) fn holds_dir(&self, dir: &str) -> bool {
        let dir = dir.trim_end_matches('/');
        let prefix = format!("{dir}/");
        let first = self.paths.partition_point(|p| p.as_str() < prefix.as_str());
        match self.paths.get(first).filter(|p| p.starts_with(&prefix)) {
            Some(p) => self.contains(p),
            None => {
                if let Ok(glob) = Glob::new(dir, Dialect::Files) {
                    self.asked_dirs(&[PathPattern { polarity: Polarity::Include, by: By::Repository, glob }]);
                }
                false
            }
        }
    }

    fn ask(&self, of: Of, patterns: &[PathPattern], unit: Option<&str>) {
        self.asked().walk(Walk::new(of, patterns, self.vendored.is_some()), unit);
    }

    /// The vendored directories (03.15); none while the roles that say them are computed.
    pub(crate) fn vendored(&self) -> &Vendored {
        static NONE: Vendored = Vendored(std::collections::BTreeSet::new());
        self.vendored.as_ref().unwrap_or(&NONE)
    }

    pub(crate) fn set_vendored(&mut self, vendored: Vendored) {
        self.vendored = Some(vendored);
    }

    /// The text of a file (lossy UTF-8), read once; `None` when it cannot be read. A path that is not a repository
    /// file is read too: a manifest named without wildcards is read from disk (spec 03). Recorded with the hash of the
    /// text given here.
    pub fn text(&self, path: &str) -> Option<Arc<str>> {
        let text = self.read_text(path).text;
        self.asked().given.reads.entry(path.to_owned()).or_insert_with(|| text.as_deref().map(hash));
        text
    }

    /// The value of `path`, a repository file (03.14), read as `format`: [`RepoFiles::parsed`]; `None` when it is not
    /// one.
    pub(crate) fn document(&self, path: &str, format: DataFormat) -> Option<Result<Value, String>> {
        self.contains(path).then(|| self.parsed(path, format))?
    }

    /// The value of `path`, listed or not, read as `format`; `None` when it cannot be read. One that does not parse is
    /// noted (03.72).
    pub(crate) fn parsed(&self, path: &str, format: DataFormat) -> Option<Result<Value, String>> {
        let parsed = format.parse(&self.text(path)?);
        if let Err(message) = &parsed {
            self.not_read(path, message.clone());
        }
        Some(parsed)
    }

    /// Notes that something of `path` could not be used (03.72).
    pub(crate) fn not_read(&self, path: &str, message: String) {
        self.unread().insert(FactNote { file: path.to_owned(), message });
    }

    /// What was read so far and could not be used, by file.
    pub(crate) fn notes(&self) -> Vec<FactNote> {
        self.unread().iter().cloned().collect()
    }

    /// The first line of `path`'s text that `pattern` matches (03.65): the kept answer while the file's identity
    /// holds, else read; a file larger than the content limit is unreadable (recorded).
    pub fn first_line(&self, path: &str, pattern: &Pattern) -> LineAnswer {
        let source = pattern.as_str();
        let kept = self.memory().and_then(|mut m| m.line(path, source, self.reader.as_ref(), &|| self.read_text(path)));
        let answer = kept.unwrap_or_else(|| {
            let text = self.read_text(path).text;
            let answer = text.map_or(LineAnswer::Unreadable, |t| first_line_of(&t, pattern));
            if let Some(mut m) = self.memory() {
                m.keep_line(path, source, answer);
            }
            answer
        });
        self.asked().given.lines.entry(source.to_owned()).or_default().insert(path.to_owned(), answer);
        answer
    }

    /// Every question asked so far with its answer, under the units and vendored directories of `rules`.
    pub(crate) fn answers(&self, rules: &PathRules) -> Answers {
        self.asked().answers(&self.paths, rules)
    }

    /// Whether every one of `answers`, taken of the listing `listing` under `rules`, is still what the files give
    /// (09.20). Only files whose identity changed are read, and the listing is walked only when it is another one: the
    /// same listing answers every question over it the same.
    #[expect(
        clippy::disallowed_methods,
        reason = "the source of an expression that compiled at load, kept in the snapshot"
    )]
    pub fn still(&self, answers: &Answers, rules: &PathRules, listing: &str) -> bool {
        answers.inner.as_ref().is_none_or(|inner| *inner == self.inner)
            && answers.reads.iter().all(|(path, read)| self.hash_of(path) == *read)
            && answers.on_disk.iter().all(|(path, there)| self.reader.exists(path) == *there)
            && answers.lines.iter().all(|(source, files)| {
                Pattern::new(source)
                    .is_ok_and(|p| files.iter().all(|(path, answer)| self.first_line(path, &p) == *answer))
            })
            && (self.listing() == listing
                || answers.listed.iter().all(|(path, listed)| self.set.contains(path) == *listed)
                    && answers.same_walks(&self.paths, rules))
    }

    /// The hash of the listing.
    pub fn listing(&self) -> String {
        crate::questions::hash_of(&self.paths)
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

    /// The hash of `path`'s text: kept while its identity holds, else of the text read.
    fn hash_of(&self, path: &str) -> Option<String> {
        let kept = self.memory().and_then(|mut m| m.hash(path, self.reader.as_ref(), &|| self.read_text(path)));
        kept.or_else(|| self.read_text(path).text.as_deref().map(hash))
    }

    fn memory(&self) -> Option<std::sync::MutexGuard<'_, Memory>> {
        self.memory.as_ref().map(|m| m.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    fn unread(&self) -> std::sync::MutexGuard<'_, BTreeSet<FactNote>> {
        self.unread.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn asked(&self) -> std::sync::MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The text of a file, read once per command.
    fn read_text(&self, path: &str) -> ReadText {
        let mut texts = self.texts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(t) = texts.get(path) {
            return t.clone();
        }
        let id = self.reader.identity(path);
        let text = self.reader.read(path).map(|b| Arc::from(String::from_utf8_lossy(&b).as_ref()));
        let read = ReadText { id, text };
        texts.insert(path.to_owned(), read.clone());
        read
    }
}

/// The hash of a text.
fn hash(text: &str) -> String {
    Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned()
}

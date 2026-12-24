//! Load issues (spec 02): every problem found while loading packs or `forge.yaml`, with its file, a JSON pointer
//! into it and a message. Loading collects them all and never stops at the first (02.51).

use std::fmt;
use std::sync::Arc;

/// Where a file comes from (spec 02): Forge's own packs, or the repository's `.forge/` (or a directory given to
/// `forge pack validate`, laid out like it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub enum Origin {
    /// A bundled pack's file, built into the binary.
    Bundled,
    /// A project pack's or the project layer's file.
    Project,
}

/// One pack file, named as the person is shown it: `packs/…` for a bundled file, its repository path for a
/// project file (02.52). The one place that rendering is decided.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileRef {
    origin: Origin,
    shown: Arc<str>,
}

impl FileRef {
    pub(crate) fn new(origin: Origin, shown: impl Into<Arc<str>>) -> FileRef {
        FileRef { origin, shown: shown.into() }
    }

    /// Where the file comes from.
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The file as shown to the person (`packs/python/rules/x.yaml`, `.forge/rules/x.yaml`).
    pub fn shown(&self) -> &str {
        &self.shown
    }
}

impl fmt::Display for FileRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.shown)
    }
}

/// Whether an issue stops a command; `error` or `warning`, as `forge pack validate --json` writes it (02.61).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub enum IssueLevel {
    /// A load issue: a command that loads packs does nothing else (02.53).
    Error,
    /// A warning (a content lint, a missing test): it never stops a command (02.60).
    Warning,
}

/// One problem in one file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Issue {
    /// The file, as shown (02.52).
    pub file: String,
    /// A JSON pointer into the file (`/enforce/0/grep/pattern`); empty for the file as a whole.
    pub pointer: String,
    /// Whether it stops a command.
    pub level: IssueLevel,
    /// What is wrong, for the pack author.
    pub message: String,
}

impl fmt::Display for Issue {
    /// `<file>: <JSON pointer>: <message>` (02.52); a whole-file issue has no pointer part.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pointer.is_empty() {
            write!(f, "{}: {}", self.file, self.message)
        } else {
            write!(f, "{}: {}: {}", self.file, self.pointer, self.message)
        }
    }
}

/// Every issue found by one load, in the order found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Issues {
    list: Vec<Issue>,
}

impl Issues {
    /// Whether a load issue (not a warning) was found.
    pub(crate) fn has_errors(&self) -> bool {
        self.list.iter().any(|i| i.level == IssueLevel::Error)
    }

    /// Every issue, errors and warnings, sorted by file then pointer.
    pub fn iter(&self) -> impl Iterator<Item = &Issue> {
        self.list.iter()
    }

    /// The load issues.
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.list.iter().filter(|i| i.level == IssueLevel::Error)
    }

    /// The issues, owned.
    pub fn into_vec(self) -> Vec<Issue> {
        self.list
    }

    pub(crate) fn push(
        &mut self,
        file: &str,
        pointer: impl Into<String>,
        level: IssueLevel,
        message: impl Into<String>,
    ) {
        self.list.push(Issue { file: file.to_owned(), pointer: pointer.into(), level, message: message.into() });
    }

    pub(crate) fn error(&mut self, file: &FileRef, pointer: impl Into<String>, message: impl Into<String>) {
        self.push(file.shown(), pointer, IssueLevel::Error, message);
    }

    pub(crate) fn warn(&mut self, file: &FileRef, pointer: impl Into<String>, message: impl Into<String>) {
        self.push(file.shown(), pointer, IssueLevel::Warning, message);
    }

    /// Sorts by file, then pointer, and drops exact repeats.
    pub(crate) fn settle(&mut self) {
        self.list.sort();
        self.list.dedup();
    }
}

impl fmt::Display for Issues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, issue) in self.list.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Issues {}

impl<'a> IntoIterator for &'a Issues {
    type Item = &'a Issue;
    type IntoIter = std::slice::Iter<'a, Issue>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

/// Appends a segment to a JSON pointer, escaped (RFC 6901).
pub(crate) fn ptr(base: &str, segment: impl fmt::Display) -> String {
    format!("{base}/{}", forge_core::keypath::escape(&segment.to_string()))
}

/// The entry of a list that is refused, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefusedEntry {
    /// Its place in the list, from 0.
    pub(crate) index: usize,
    /// Why.
    pub(crate) why: String,
}

impl RefusedEntry {
    /// Each of `list` read by `read`, the first refused one with its place.
    pub(crate) fn each<S, T, E: fmt::Display>(
        list: &[S],
        read: impl Fn(&S) -> Result<T, E>,
    ) -> Result<Vec<T>, RefusedEntry> {
        let read = |(index, s)| read(s).map_err(|e| RefusedEntry { index, why: e.to_string() });
        list.iter().enumerate().map(read).collect()
    }
}

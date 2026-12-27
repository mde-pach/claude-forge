//! What Forge observed of the repository's files, kept between commands (03.64, 03.65): each file's identity and
//! hash, the answers its text gave (the first line a content test finds), and the files' roles. An answer stands while
//! the file's identity is the one it was observed under; a file whose identity changed is read again, and its
//! answers stand still when its bytes did not change.
//!
//! The memory is a cache: a lost or stale write costs a read, never a wrong answer, since every entry carries the
//! identity it is valid for. It is kept in a state file of Forge's (12.44).

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use forge_core::fs::Identity;
use forge_core::hash::Sha256Hex;
use forge_core::state::{StateError, StateFile};
use forge_core::world::home::Home;
use serde::{Deserialize, Serialize};

use crate::files::ReadText;
use crate::ports::ReadFile;

/// The clock resolution an identity is not trusted within: a file modified this close to the memory's writing may
/// have been modified again without its modification time changing (git's "racily clean" entries).
const RACY_NS: u64 = 2_000_000_000;

/// The answer of a content test over a file's text: the first matching line (from 1), none, or a file that could not be
/// read (missing, or larger than the content limit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineAnswer {
    /// The file could not be read.
    Unreadable,
    /// No line matches.
    None,
    /// The first line that matches.
    At(usize),
}

/// A file as it was observed.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Seen {
    id: Identity,
    hash: String,
    lines: BTreeMap<String, LineAnswer>,
}

/// The files' roles, as [`crate::roles`] keeps them: under the key of their inputs, each file's roles by position.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct KeptRoles {
    pub(crate) key: String,
    pub(crate) names: Vec<String>,
    pub(crate) files: BTreeMap<String, Vec<u16>>,
}

/// What is kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct KeptMemory {
    version: String,
    files: BTreeMap<String, Seen>,
    roles: Option<KeptRoles>,
}

/// The state of a file in this process: its observation, valid now, or none (no identity: not kept).
enum Now {
    Valid,
    Unknown,
}

/// The memory of one command: what was kept, checked file by file as it is asked.
pub(crate) struct Memory {
    file: StateFile<KeptMemory>,
    kept: KeptMemory,
    /// When it was written: the memory file's modification time, by the clock that stamps the files.
    written_ns: u64,
    checked: HashMap<String, Now>,
    changed: bool,
}

impl std::fmt::Debug for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Memory").field("files", &self.kept.files.len()).field("changed", &self.changed).finish()
    }
}

impl Memory {
    /// What is kept at `path`, a state file of `home`, when this Forge kept it.
    pub(crate) fn recall(home: &Home, path: PathBuf) -> Memory {
        let file = StateFile::<KeptMemory>::new(home, path);
        let kept = Some(file.read()).filter(|k| k.version == forge_core::FORGE_VERSION).unwrap_or_default();
        let written_ns = Identity::of(file.path()).map_or(0, |id| id.modified_ns);
        Memory { file, kept, written_ns, checked: HashMap::new(), changed: false }
    }

    /// Makes `path`'s observation valid now: kept as it is when its identity holds, its answers kept when its bytes
    /// did not change, else started anew from `read` (called only when needed). Whether the file has one.
    fn check(&mut self, path: &str, reader: &dyn ReadFile, read: &dyn Fn() -> ReadText) -> bool {
        if let Some(now) = self.checked.get(path) {
            return matches!(now, Now::Valid);
        }
        let Some(id) = reader.identity(path) else {
            self.checked.insert(path.to_owned(), Now::Unknown);
            return false;
        };
        let written = self.written_ns;
        let trusted = self.kept.files.get(path).is_some_and(|s| s.id == id && s.id.modified_ns + RACY_NS < written);
        if !trusted {
            // the identity the text was read under, not one seen after
            let ReadText { id: Some(id), text: Some(t) } = read() else {
                self.checked.insert(path.to_owned(), Now::Unknown);
                return false;
            };
            let hash = Sha256Hex::of_bytes(t.as_bytes()).as_str().to_owned();
            let seen = match self.kept.files.remove(path) {
                Some(s) if s.hash == hash => Seen { id, ..s },
                _ => Seen { id, hash, lines: BTreeMap::new() },
            };
            self.kept.files.insert(path.to_owned(), seen);
            self.changed = true;
        }
        self.checked.insert(path.to_owned(), Now::Valid);
        true
    }

    /// The hash of `path`'s text, from its observation when it is valid.
    pub(crate) fn hash(&mut self, path: &str, reader: &dyn ReadFile, read: &dyn Fn() -> ReadText) -> Option<String> {
        if self.check(path, reader, read) { self.kept.files.get(path).map(|s| s.hash.clone()) } else { None }
    }

    /// The kept answer of `pattern` over `path`, when its observation is valid and holds it.
    pub(crate) fn line(
        &mut self,
        path: &str,
        pattern: &str,
        reader: &dyn ReadFile,
        read: &dyn Fn() -> ReadText,
    ) -> Option<LineAnswer> {
        if !self.check(path, reader, read) {
            return None;
        }
        self.kept.files.get(path).and_then(|s| s.lines.get(pattern).copied())
    }

    /// Keeps the answer of `pattern` over `path` (whose observation is valid).
    pub(crate) fn keep_line(&mut self, path: &str, pattern: &str, answer: LineAnswer) {
        if let Some(s) = self.kept.files.get_mut(path) {
            s.lines.insert(pattern.to_owned(), answer);
            self.changed = true;
        }
    }

    /// The roles kept, when kept under `key`.
    pub(crate) fn roles(&self, key: &str) -> Option<&KeptRoles> {
        self.kept.roles.as_ref().filter(|r| r.key == key)
    }

    /// Keeps the files' roles.
    pub(crate) fn keep_roles(&mut self, roles: KeptRoles) {
        self.kept.roles = Some(roles);
        self.changed = true;
    }

    /// Writes what changed, the files no longer listed dropped.
    pub(crate) fn write(&mut self, listed: &dyn Fn(&str) -> bool) -> Result<(), StateError> {
        if !self.changed {
            return Ok(());
        }
        self.kept.files.retain(|p, _| listed(p));
        self.kept.version = forge_core::FORGE_VERSION.to_owned();
        self.file.write(&self.kept)?;
        self.changed = false;
        Ok(())
    }
}

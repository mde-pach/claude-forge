//! The session store (spec 09 "Session store", Formats): one directory per session under the state root, one file
//! per item, each item one type. Every write goes through a temporary file and a rename (09.104); updates of the
//! store are made under an exclusive file lock on the session's `lock` file (09.107), always re-reading the item
//! they change. No item is meant by a file's existence alone (09.106): a missing file is the item's default value.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use forge_capabilities::CapabilityMemory;
use forge_core::fs::{Mode, write_atomic_mode};
use forge_core::ids::RuleId;
use forge_guard::BehaviourState;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;
use crate::hook::event::ToolUseId;
use crate::hook::response::Verdict;
use crate::hook::review::{AskKey, Review};
use crate::hook::turn::Turn;

/// Findings held for a batch (09.61): each file judged and its finding lines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Held {
    /// When they were held (seconds since the epoch), for the held-findings sweep.
    pub at: u64,
    /// Each judged file's finding lines (empty: judged clean).
    pub files: BTreeMap<String, Vec<String>>,
}

/// A Bash or server edit call's snapshot before it ran (09.52, 09.53).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "snapshot", rename_all = "lowercase")]
pub(crate) enum BashSnap {
    /// The working tree as a git tree.
    Before {
        /// The tree id.
        tree: String,
    },
    /// Past the snapshot budget: the call's changes are left to Stop.
    Skipped,
    /// `post-tool` collected the files the call changed, for the call's `post-tool-types` (09.66).
    Changed {
        /// The files (repository paths).
        files: Vec<String>,
    },
}

/// The previous copy of a file the session wrote outside the repository this turn (09.60).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "previous", rename_all = "kebab-case")]
pub(crate) enum Mirrored {
    /// Copied under the store's `mirror/`, as this file name.
    Copied {
        /// The copy's file name.
        copy: String,
    },
    /// It did not exist.
    Absent,
    /// Larger than the copy budget, or unreadable: not copied, so the file is judged as a whole.
    NotCopied,
}

/// The behaviour counts: per agent (`main`, `agent-<id>`), per behaviour policy.
pub(crate) type BehaviourCounts = BTreeMap<String, BTreeMap<RuleId, BehaviourState>>;

/// Everything the session remembers, read once per hook process.
#[derive(Debug, Clone, Default)]
pub(crate) struct SessionState {
    /// The turn.
    pub turn: Turn,
    /// Reviews, oldest first.
    pub reviews: Vec<Review>,
    /// Verdicts per ask key.
    pub verdicts: BTreeMap<AskKey, Verdict>,
    /// The session's reviewers' agent ids.
    pub reviewers: BTreeSet<String>,
    /// Capabilities told (spec 09 "told").
    pub told: CapabilityMemory,
    /// Behaviour counts.
    pub behaviour: BehaviourCounts,
    /// Held findings per call.
    pub held: BTreeMap<ToolUseId, Held>,
    /// The outside mirror: each absolute path written outside the repository this turn, its previous copy.
    pub mirror: BTreeMap<String, Mirrored>,
    /// The norm updates told this session (05.11–05.13), each once.
    pub norms_told: BTreeSet<String>,
    /// The rules the agent was last told are not enforced, with why (09.63).
    pub not_enforced: BTreeMap<String, String>,
    /// The ecosystems whose environment the session waits for, and the env file to activate it in (09.115).
    pub awaiting: Awaiting,
}

/// The environments a session waits for (09.115): none when `ecosystems` is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Awaiting {
    /// The `CLAUDE_ENV_FILE` SessionStart was given.
    pub file: PathBuf,
    /// The ecosystems with no environment found yet.
    pub ecosystems: Vec<String>,
}

/// One item of the store and its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case", suffix = ".json")]
enum Item {
    Turn,
    Reviews,
    Verdicts,
    Reviewers,
    Told,
    Behaviour,
    Held,
    Mirror,
    #[strum(serialize = "norms")]
    NormsTold,
    NotEnforced,
    Awaiting,
}

/// The exclusive lock on a session's store, released when dropped.
#[derive(Debug)]
pub(crate) struct StoreLock {
    file: File,
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// One session's store.
#[derive(Debug, Clone)]
pub(crate) struct SessionStore {
    dir: PathBuf,
}

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;

/// Creates `dir` and its missing parents readable by the user only (09.104).
pub(crate) fn private_dir(dir: &Path) -> Result<(), HookError> {
    std::fs::DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(dir).map_err(|e| HookError::state(dir, e))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(PRIVATE_DIR)).map_err(|e| HookError::state(dir, e))
}

/// Writes `value` as JSON at `path`, privately and atomically.
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), HookError> {
    let bytes = serde_json::to_vec(value).map_err(|e| HookError::Stored { path: path.to_path_buf(), source: e })?;
    write_atomic_mode(path, &bytes, Mode::Set(PRIVATE_FILE)).map_err(|e| HookError::state(path, e.source))
}

/// Reads JSON at `path`; the default value when there is no file.
pub(crate) fn read_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T, HookError> {
    match std::fs::read(path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| HookError::Stored { path: path.to_path_buf(), source: e })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(HookError::state(path, e)),
    }
}

impl SessionStore {
    /// The store at `dir` (created when first written).
    pub(crate) fn at(dir: PathBuf) -> SessionStore {
        SessionStore { dir }
    }

    /// Its directory.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Where turn bases keep their copies.
    pub(crate) fn bases_dir(&self) -> PathBuf {
        self.dir.join("bases")
    }

    /// Where the outside mirror keeps its copies.
    pub(crate) fn mirror_dir(&self) -> PathBuf {
        self.dir.join("mirror")
    }

    /// Where Bash snapshots keep their indexes and objects.
    pub(crate) fn bash_dir(&self) -> PathBuf {
        self.dir.join("bash")
    }

    /// Takes the store's exclusive lock, waiting for another hook process of the session to release it.
    pub(crate) fn lock(&self) -> Result<StoreLock, HookError> {
        private_dir(&self.dir)?;
        let path = self.dir.join("lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| HookError::state(&path, e))?;
        file.lock().map_err(|e| HookError::state(&path, e))?;
        Ok(StoreLock { file })
    }

    fn path(&self, item: Item) -> PathBuf {
        self.dir.join(item.to_string())
    }

    fn read<T: DeserializeOwned + Default>(&self, item: Item) -> Result<T, HookError> {
        read_json(&self.path(item))
    }

    fn write<T: Serialize>(&self, item: Item, value: &T) -> Result<(), HookError> {
        private_dir(&self.dir)?;
        write_json(&self.path(item), value)
    }

    fn update<T: DeserializeOwned + Default + Serialize>(
        &self,
        item: Item,
        change: impl FnOnce(&mut T),
    ) -> Result<(), HookError> {
        let mut value: T = self.read(item)?;
        change(&mut value);
        self.write(item, &value)
    }

    /// Every item (a missing one is its default).
    pub(crate) fn load(&self) -> Result<SessionState, HookError> {
        let reviews: Vec<Review> = self.read(Item::Reviews)?;
        let verdicts: Vec<(AskKey, Verdict)> = self.read(Item::Verdicts)?;
        let held: Vec<(ToolUseId, Held)> = self.read(Item::Held)?;
        let mirror: Vec<(String, Mirrored)> = self.read(Item::Mirror)?;
        Ok(SessionState {
            turn: self.read(Item::Turn)?,
            reviews,
            verdicts: verdicts.into_iter().collect(),
            reviewers: self.read(Item::Reviewers)?,
            told: self.read(Item::Told)?,
            behaviour: self.read(Item::Behaviour)?,
            held: held.into_iter().collect(),
            mirror: mirror.into_iter().collect(),
            norms_told: self.read(Item::NormsTold)?,
            not_enforced: self.read(Item::NotEnforced)?,
            awaiting: self.read(Item::Awaiting)?,
        })
    }

    /// Replaces the turn.
    pub(crate) fn set_turn(&self, turn: &Turn) -> Result<(), HookError> {
        self.write(Item::Turn, turn)
    }

    /// Changes the turn as it is now.
    pub(crate) fn update_turn(&self, change: impl FnOnce(Turn) -> Turn) -> Result<(), HookError> {
        let turn: Turn = self.read(Item::Turn)?;
        self.write(Item::Turn, &change(turn))
    }

    /// Changes the reviews.
    pub(crate) fn update_reviews(&self, change: impl FnOnce(&mut Vec<Review>)) -> Result<(), HookError> {
        self.update(Item::Reviews, change)
    }

    /// Records a verdict.
    pub(crate) fn add_verdict(&self, key: &AskKey, verdict: &Verdict) -> Result<(), HookError> {
        self.update(Item::Verdicts, |v: &mut Vec<(AskKey, Verdict)>| {
            v.retain(|(k, _)| k != key);
            v.push((key.clone(), verdict.clone()));
        })
    }

    /// Adds a reviewer.
    pub(crate) fn add_reviewer(&self, agent: &str) -> Result<(), HookError> {
        self.update(Item::Reviewers, |r: &mut BTreeSet<String>| {
            r.insert(agent.to_owned());
        })
    }

    /// Replaces the rules told as not enforced.
    pub(crate) fn set_not_enforced(&self, told: &BTreeMap<String, String>) -> Result<(), HookError> {
        self.write(Item::NotEnforced, told)
    }

    /// Replaces the environments the session waits for.
    pub(crate) fn set_awaiting(&self, awaiting: &Awaiting) -> Result<(), HookError> {
        self.write(Item::Awaiting, awaiting)
    }

    /// Remembers norm updates as told.
    pub(crate) fn add_norms_told(&self, told: &[String]) -> Result<(), HookError> {
        self.update(Item::NormsTold, |t: &mut BTreeSet<String>| {
            t.extend(told.iter().cloned());
        })
    }

    /// Replaces the capability memory.
    pub(crate) fn set_told(&self, told: &CapabilityMemory) -> Result<(), HookError> {
        self.write(Item::Told, told)
    }

    /// Records one behaviour state of one agent.
    pub(crate) fn set_behaviour(&self, agent: &str, policy: &RuleId, state: &BehaviourState) -> Result<(), HookError> {
        self.update(Item::Behaviour, |b: &mut BehaviourCounts| {
            let mine = b.entry(agent.to_owned()).or_default();
            if *state == BehaviourState::default() {
                mine.remove(policy);
            } else {
                mine.insert(policy.clone(), state.clone());
            }
        })
    }

    /// Holds a call's findings for its batch, dropping held findings older than `cutoff`.
    pub(crate) fn hold(&self, id: &ToolUseId, held: &Held, cutoff: u64) -> Result<(), HookError> {
        self.update(Item::Held, |h: &mut Vec<(ToolUseId, Held)>| {
            h.retain(|(k, v)| k != id && v.at >= cutoff);
            h.push((id.clone(), held.clone()));
        })
    }

    /// Takes the held findings of `ids` out.
    pub(crate) fn release(&self, ids: &[ToolUseId]) -> Result<(), HookError> {
        self.update(Item::Held, |h: &mut Vec<(ToolUseId, Held)>| h.retain(|(k, _)| !ids.contains(k)))
    }

    fn bash_meta(&self, id: &ToolUseId) -> PathBuf {
        self.bash_dir().join(format!("{}.json", id.as_str()))
    }

    /// A call's Bash snapshot.
    pub(crate) fn bash(&self, id: &ToolUseId) -> Result<Option<BashSnap>, HookError> {
        read_json(&self.bash_meta(id))
    }

    /// Records a call's Bash snapshot.
    pub(crate) fn set_bash(&self, id: &ToolUseId, snap: &BashSnap) -> Result<(), HookError> {
        private_dir(&self.bash_dir())?;
        write_json(&self.bash_meta(id), snap)
    }

    /// Records the files a call changed for its `post-tool-types`, its snapshot's index no longer needed.
    pub(crate) fn bash_changed(&self, id: &ToolUseId, files: &[String]) -> Result<(), HookError> {
        let _ = std::fs::remove_file(self.bash_dir().join(format!("{}.index", id.as_str())));
        self.set_bash(id, &BashSnap::Changed { files: files.to_vec() })
    }

    /// Mirrors `path` (absolute, outside the repository) unless this turn already did: its content now is its
    /// previous copy (09.60).
    pub(crate) fn mirror(&self, path: &Path, copy_bytes: u64) -> Result<(), HookError> {
        let key = path.to_string_lossy().into_owned();
        let dir = self.mirror_dir();
        self.update(Item::Mirror, |m: &mut Vec<(String, Mirrored)>| {
            if m.iter().any(|(k, _)| *k == key) {
                return;
            }
            let entry = match std::fs::metadata(path) {
                Err(_) => Mirrored::Absent,
                Ok(meta) if meta.len() > copy_bytes => Mirrored::NotCopied,
                Ok(_) => {
                    let copy = forge_core::hash::Sha256Hex::of_bytes(key.as_bytes()).as_str().to_owned();
                    let copied = private_dir(&dir).is_ok()
                        && std::fs::read(path)
                            .is_ok_and(|b| write_atomic_mode(&dir.join(&copy), &b, Mode::Set(PRIVATE_FILE)).is_ok());
                    if copied { Mirrored::Copied { copy } } else { Mirrored::NotCopied }
                }
            };
            m.push((key.clone(), entry));
        })
    }

    /// Empties the outside mirror (09.37).
    pub(crate) fn clear_mirror(&self) -> Result<(), HookError> {
        let _ = std::fs::remove_dir_all(self.mirror_dir());
        self.write(Item::Mirror, &Vec::<(String, Mirrored)>::new())
    }

    /// Forgets a call's Bash snapshot.
    pub(crate) fn drop_bash(&self, id: &ToolUseId) {
        let _ = std::fs::remove_file(self.bash_meta(id));
        let _ = std::fs::remove_file(self.bash_dir().join(format!("{}.index", id.as_str())));
    }
}

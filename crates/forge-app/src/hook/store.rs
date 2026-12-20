//! The session store (spec 09 "Session store", Formats): one directory per session under the state root, one state
//! file per item, each item one type, written privately through a temporary file and a rename (09.104). Every change
//! of an item is made under its lock on the item as it is then (09.107); a hook that decides on the whole store holds
//! the session's lock while it does. No item is meant by a file's existence alone (09.106): a missing file is the
//! item's default value.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_capabilities::{CapabilityMemory, MemoryChange};
use forge_core::fs::{Lock, Mode, write_atomic};
use forge_core::ids::RuleId;
use forge_core::state::{STATE_WAIT, StateFile};
use forge_core::world::home::Home;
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
}

/// One session's store.
#[derive(Debug, Clone)]
pub(crate) struct SessionStore {
    home: Home,
    dir: PathBuf,
}

impl SessionStore {
    /// The store at `dir`, a session directory of `home` (created when first written).
    pub(crate) fn at(home: &Home, dir: PathBuf) -> SessionStore {
        SessionStore { home: home.clone(), dir }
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

    /// Takes the session's lock (its `lock` file), waiting for another hook process of the session to release it.
    pub(crate) fn lock(&self) -> Result<Lock, HookError> {
        Ok(Lock::take(&self.dir.join("lock"), STATE_WAIT)?)
    }

    fn file<T: Serialize + DeserializeOwned + Default>(&self, item: Item) -> StateFile<T> {
        StateFile::new(&self.home, self.dir.join(item.to_string()))
    }

    fn read<T: Serialize + DeserializeOwned + Default>(&self, item: Item) -> T {
        self.file(item).read()
    }

    fn write<T: Serialize + DeserializeOwned + Default>(&self, item: Item, value: &T) -> Result<(), HookError> {
        Ok(self.file(item).write(value)?)
    }

    fn update<T: Serialize + DeserializeOwned + Default>(
        &self,
        item: Item,
        change: impl FnOnce(&mut T),
    ) -> Result<(), HookError> {
        Ok(self.file(item).update(change)?)
    }

    /// Every item (a missing one is its default).
    pub(crate) fn load(&self) -> SessionState {
        let reviews: Vec<Review> = self.read(Item::Reviews);
        let verdicts: Vec<(AskKey, Verdict)> = self.read(Item::Verdicts);
        let held: Vec<(ToolUseId, Held)> = self.read(Item::Held);
        let mirror: Vec<(String, Mirrored)> = self.read(Item::Mirror);
        SessionState {
            turn: self.read(Item::Turn),
            reviews,
            verdicts: verdicts.into_iter().collect(),
            reviewers: self.read(Item::Reviewers),
            told: self.read(Item::Told),
            behaviour: self.read(Item::Behaviour),
            held: held.into_iter().collect(),
            mirror: mirror.into_iter().collect(),
            norms_told: self.read(Item::NormsTold),
            not_enforced: self.read(Item::NotEnforced),
        }
    }

    /// Changes the turn as it is now.
    pub(crate) fn update_turn(&self, change: impl FnOnce(Turn) -> Turn) -> Result<(), HookError> {
        self.update(Item::Turn, |t: &mut Turn| *t = change(std::mem::take(t)))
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

    /// Changes the rules told as not enforced: a rule with why joins, one without leaves.
    pub(crate) fn change_not_enforced(&self, changes: &BTreeMap<String, Option<String>>) -> Result<(), HookError> {
        self.update(Item::NotEnforced, |told: &mut BTreeMap<String, String>| {
            for (rule, why) in changes {
                match why {
                    Some(why) => told.insert(rule.clone(), why.clone()),
                    None => told.remove(rule),
                };
            }
        })
    }

    /// Remembers norm updates as told.
    pub(crate) fn add_norms_told(&self, told: &[String]) -> Result<(), HookError> {
        self.update(Item::NormsTold, |t: &mut BTreeSet<String>| {
            t.extend(told.iter().cloned());
        })
    }

    /// Changes the capability memory.
    pub(crate) fn change_told(&self, change: &MemoryChange) -> Result<(), HookError> {
        self.update(Item::Told, |told: &mut CapabilityMemory| change.apply(told))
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

    fn bash_meta(&self, id: &ToolUseId) -> StateFile<Option<BashSnap>> {
        StateFile::new(&self.home, self.bash_dir().join(format!("{}.json", id.as_str())))
    }

    /// A call's Bash snapshot.
    pub(crate) fn bash(&self, id: &ToolUseId) -> Option<BashSnap> {
        self.bash_meta(id).read()
    }

    /// Records a call's Bash snapshot.
    pub(crate) fn set_bash(&self, id: &ToolUseId, snap: &BashSnap) -> Result<(), HookError> {
        Ok(self.bash_meta(id).write(&Some(snap.clone()))?)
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
                    let copied =
                        std::fs::read(path).is_ok_and(|b| write_atomic(&dir.join(&copy), &b, Mode::Private).is_ok());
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
        self.bash_meta(id).remove();
        let _ = std::fs::remove_file(self.bash_dir().join(format!("{}.index", id.as_str())));
    }
}

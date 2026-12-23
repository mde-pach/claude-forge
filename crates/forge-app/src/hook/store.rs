//! The session store (spec 09 "Session store", Formats): one directory per session under the state root, one state
//! file per item, each item one type, written privately through a temporary file and a rename (09.104). The store
//! owns its locking: each method changes its item under that item's lock, on the item as it is then, and gives back what
//! that change answers (09.107): what a decision needs of a state its own event changes is that answer, so no caller
//! holds a lock around a decision. No item is meant by a file's existence alone (09.106): a missing file is the
//! item's default value.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_capabilities::{CapabilityMemory, MemoryStore};
use forge_core::fs::{HeldDir, Mode, write_atomic};
use forge_core::state::StateFile;
use forge_core::world::home::Home;
use forge_guard::BehaviourStates;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;
use crate::hook::event::ToolUseId;
use crate::hook::review::{self, Review, Reviewer, ReviewerEvent};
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
type BehaviourCounts = BTreeMap<String, BehaviourStates>;

/// What a hook reads of the session, once per process: for what it changes and decides on, it calls the store's
/// transitions instead (09.107).
#[derive(Debug, Clone, Default)]
pub(crate) struct SessionState {
    /// The turn.
    pub turn: Turn,
    /// The reviews; the unanswered ones in the order they are given.
    pub reviews: Vec<Review>,
    /// The session's reviewers, by agent id.
    pub reviewers: BTreeMap<String, Reviewer>,
    /// Capabilities told (spec 09 "told").
    pub told: CapabilityMemory,
    /// The outside mirror: each absolute path written outside the repository this turn, its previous copy.
    pub mirror: BTreeMap<String, Mirrored>,
}

/// One item of the store and its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "snake_case", suffix = ".json")]
enum Item {
    Turn,
    Reviews,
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

    fn file<T: Serialize + DeserializeOwned + Default>(&self, item: Item) -> StateFile<T> {
        StateFile::new(&self.home, self.dir.join(item.to_string()))
    }

    fn read<T: Serialize + DeserializeOwned + Default>(&self, item: Item) -> T {
        self.file(item).read()
    }

    fn write<T: Serialize + DeserializeOwned + Default>(&self, item: Item, value: &T) -> Result<(), HookError> {
        Ok(self.file(item).write(value)?)
    }

    fn update<T: Serialize + DeserializeOwned + Default, R>(
        &self,
        item: Item,
        change: impl FnOnce(&mut T) -> R,
    ) -> Result<R, HookError> {
        Ok(self.file(item).update(change)?)
    }

    /// What a hook reads (a missing item is its default).
    pub(crate) fn load(&self) -> SessionState {
        let mirror: Vec<(String, Mirrored)> = self.read(Item::Mirror);
        SessionState {
            turn: self.read(Item::Turn),
            reviews: self.read(Item::Reviews),
            reviewers: self.read(Item::Reviewers),
            told: self.read(Item::Told),
            mirror: mirror.into_iter().collect(),
        }
    }

    /// What a hook that may read the turn's copies reads: the state, with a hold on them (09.36) while the hook runs. A
    /// turn opened between the two is the one read.
    pub(crate) fn load_held(&self) -> Result<(SessionState, Option<HeldDir>), HookError> {
        let mut state = self.load();
        while let Some(base) = state.turn.base() {
            if let Some(held) = base.hold()? {
                return Ok((state, Some(held)));
            }
            let now = self.load();
            if now.turn.base().is_none_or(|b| b.copies() == base.copies()) {
                // removed by hand: what needs them says so
                return Ok((now, None));
            }
            state = now;
        }
        Ok((state, None))
    }

    /// Removes every directory of copies that is not the current turn's and that no run holds (09.36).
    pub(crate) fn sweep_bases(&self) -> Result<(), HookError> {
        for dir in std::fs::read_dir(self.bases_dir()).into_iter().flatten().flatten().map(|e| e.path()) {
            let current = || self.read::<Turn>(Item::Turn).base().is_some_and(|b| b.copies() == dir);
            forge_core::fs::drop_unheld(&dir, current)?;
        }
        Ok(())
    }

    /// A change of the turn, with its answer.
    pub(crate) fn turn<R>(&self, change: impl FnOnce(&mut Turn) -> R) -> Result<R, HookError> {
        self.update(Item::Turn, change)
    }

    /// A change of the reviews, with its answer.
    pub(crate) fn reviews<R>(&self, change: impl FnOnce(&mut Vec<Review>) -> R) -> Result<R, HookError> {
        self.update(Item::Reviews, change)
    }

    /// A change of one agent's behaviour states, with its answer.
    pub(crate) fn behaviours<R>(
        &self,
        agent: &str,
        change: impl FnOnce(&mut BehaviourStates) -> R,
    ) -> Result<R, HookError> {
        self.update(Item::Behaviour, |b: &mut BehaviourCounts| change(b.entry(agent.to_owned()).or_default()))
    }

    /// What happens to the reviewer `agent`: where it is then; `None` for an agent that is no reviewer.
    pub(crate) fn reviewer(&self, agent: &str, event: ReviewerEvent) -> Result<Option<Reviewer>, HookError> {
        self.update(Item::Reviewers, |all| review::advance(all, agent, event))
    }

    /// Takes in what a run judged (09.63): each rule not enforced joins the list with why, each other leaves it. The
    /// list, when that changed it.
    pub(crate) fn not_enforced(
        &self,
        judged: &BTreeMap<String, Option<String>>,
    ) -> Result<Option<BTreeMap<String, String>>, HookError> {
        self.update(Item::NotEnforced, |list: &mut BTreeMap<String, String>| {
            let before = list.clone();
            for (rule, why) in judged {
                match why {
                    Some(why) => list.insert(rule.clone(), why.clone()),
                    None => list.remove(rule),
                };
            }
            (*list != before).then(|| list.clone())
        })
    }

    /// Which of the norm updates `updates` were not told this session, now told (05.11–05.13).
    pub(crate) fn claim_norms(&self, updates: Vec<String>) -> Result<Vec<String>, HookError> {
        self.update(Item::NormsTold, |told: &mut BTreeSet<String>| {
            updates.into_iter().filter(|u| told.insert(u.clone())).collect()
        })
    }

    /// Holds a call's findings for its batch, dropping held findings older than `cutoff`.
    pub(crate) fn hold(&self, id: &ToolUseId, held: &Held, cutoff: u64) -> Result<(), HookError> {
        self.update(Item::Held, |h: &mut Vec<(ToolUseId, Held)>| {
            h.retain(|(k, v)| k != id && v.at >= cutoff);
            h.push((id.clone(), held.clone()));
        })
    }

    /// Takes the held findings of `ids` out, in that order.
    pub(crate) fn take_held(&self, ids: &[ToolUseId]) -> Result<Vec<Held>, HookError> {
        self.update(Item::Held, |all: &mut Vec<(ToolUseId, Held)>| {
            let mut taken: BTreeMap<ToolUseId, Held> = all.extract_if(.., |(id, _)| ids.contains(id)).collect();
            ids.iter().filter_map(|id| taken.remove(id)).collect()
        })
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

impl MemoryStore for SessionStore {
    type Error = HookError;

    fn change<R>(&self, change: impl FnOnce(&mut CapabilityMemory) -> R) -> Result<R, HookError> {
        self.update(Item::Told, change)
    }
}

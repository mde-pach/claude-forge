//! The capability log (05.48, 05.60; Formats "Capability log line"), `<state>/<repo-id>/capabilities.log`: one
//! tab-separated line per selector decision and per load. The one reader and writer of that file.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use forge_core::ids::{CapabilityId, SessionId};
use forge_core::world::home::{Home, RepoId};

use crate::error::StoreError;
use crate::select::{Decision, Verdict};

/// One line of the log.
#[derive(Debug, Clone, PartialEq)]
pub enum LogEntry {
    /// The selector decided on a capability at a trigger.
    Decision {
        /// When (since the Unix epoch).
        at: Duration,
        /// The session.
        session: SessionId,
        /// The decision.
        decision: Decision,
    },
    /// The agent loaded a capability with `claude-forge use`.
    Load {
        /// When.
        at: Duration,
        /// The session.
        session: SessionId,
        /// The capability.
        capability: CapabilityId,
    },
}

impl LogEntry {
    /// The line, without its newline.
    pub fn line(&self) -> String {
        match self {
            LogEntry::Decision { at, session, decision } => format!(
                "{}\t{session}\tdecision\t{}\t{}\t{}",
                at.as_secs(),
                decision.id,
                decision.values_text(),
                decision.verdict
            ),
            LogEntry::Load { at, session, capability } => format!("{}\t{session}\tload\t{capability}", at.as_secs()),
        }
    }
}

/// What the log says of one capability (05.49).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Triggers the selector decided on it at.
    pub decided: u64,
    /// Triggers it was selected at.
    pub selected: u64,
    /// Loads by the agent.
    pub loaded: u64,
}

/// A repository's capability log.
#[derive(Debug, Clone)]
pub struct CapabilityLog {
    path: PathBuf,
}

impl CapabilityLog {
    /// The log of repository `repo`.
    pub fn new(home: &Home, repo: &RepoId) -> CapabilityLog {
        CapabilityLog { path: home.capability_log(repo) }
    }

    /// Appends `entries`, in one write.
    pub fn append(&self, entries: &[LogEntry]) -> Result<(), StoreError> {
        let lines: Vec<String> = entries.iter().map(LogEntry::line).collect();
        forge_core::fs::append(&self.path, &lines).map_err(|e| StoreError::Write { path: e.path, source: e.source })
    }

    /// The counts per capability; an absent log counts nothing, a line not of the format is skipped.
    pub fn counts(&self) -> Result<BTreeMap<CapabilityId, Counts>, StoreError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(source) => {
                return Err(StoreError::Read { path: self.path.clone(), source });
            }
        };
        let mut out: BTreeMap<CapabilityId, Counts> = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                [_, _, "decision", id, _, verdict] => {
                    let Ok(id) = CapabilityId::parse(id) else {
                        continue;
                    };
                    let c = out.entry(id).or_default();
                    c.decided += 1;
                    c.selected += u64::from(*verdict == <&str>::from(Verdict::Selected));
                }
                [_, _, "load", id] => {
                    let Ok(id) = CapabilityId::parse(id) else {
                        continue;
                    };
                    out.entry(id).or_default().loaded += 1;
                }
                _ => {}
            }
        }
        Ok(out)
    }
}

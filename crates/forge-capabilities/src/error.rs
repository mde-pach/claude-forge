//! The failures of this crate, typed until the edge renders them (ARCHITECTURE.md design rule 7).

use std::path::PathBuf;
use std::time::Duration;

use forge_core::config::ConfigError;
use forge_core::output::{Note, NoteKind};

/// The consent and key store, or the capability log, cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// A file or directory cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// A file or directory cannot be written.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The path.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// Another Forge process held the file's lock past the wait (12.44).
    #[error(transparent)]
    Lock(#[from] forge_core::fs::LockError),
}

/// Whether the selector is asked on this machine cannot be told: it is not asked.
#[derive(Debug, thiserror::Error)]
pub enum SelectorUnusable {
    /// Its configuration (05.47).
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The consent or the key (05.40).
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl SelectorUnusable {
    /// The one note it leaves for the person (05.47).
    pub fn note(&self) -> Note {
        let kind = match self {
            SelectorUnusable::Config(e) => e.note_kind(),
            SelectorUnusable::Store(_) => NoteKind::Machine,
        };
        Note::new(kind, format!("the capability selector is off: {self}"))
    }
}

/// Why one selector call gave no answer (05.43–05.45). Never reaches the agent; never retried (05.46).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectorError {
    /// No answer within the configured time.
    #[error("the capability selector gave no answer within {} ms", .0.as_millis())]
    TimedOut(Duration),
    /// The service could not be reached.
    #[error("the capability selector could not be reached ({0})")]
    Unreachable(String),
    /// The service's rate limit was reached.
    #[error("the capability selector's rate limit was reached (HTTP {0})")]
    RateLimited(u16),
    /// The service is overloaded.
    #[error("the capability selector is overloaded (HTTP {0})")]
    Overloaded(u16),
    /// The key was refused.
    #[error(
        "the capability selector refused the key (HTTP {0}); give another key with `{program} apply --user`",
        program = forge_core::PROGRAM
    )]
    KeyRefused(u16),
    /// Any other refusal.
    #[error("the capability selector refused the call (HTTP {0})")]
    Refused(u16),
    /// The answer does not parse.
    #[error("the capability selector's answer does not parse ({0})")]
    Unparsable(String),
}

impl SelectorError {
    /// Its note kind: the machine for time, reach, rate and load; `config` for a refused key; `forge-failure` else.
    pub fn note_kind(&self) -> NoteKind {
        match self {
            SelectorError::TimedOut(_)
            | SelectorError::Unreachable(_)
            | SelectorError::RateLimited(_)
            | SelectorError::Overloaded(_) => NoteKind::Machine,
            SelectorError::KeyRefused(_) => NoteKind::Config,
            SelectorError::Refused(_) | SelectorError::Unparsable(_) => NoteKind::ForgeFailure,
        }
    }

    /// The one note it leaves for the person (05.43–05.45).
    pub fn note(&self) -> Note {
        Note::new(self.note_kind(), format!("{self}; no capability was selected"))
    }
}

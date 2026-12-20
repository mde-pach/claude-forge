//! The failures of this crate, typed until the edge renders them (ARCHITECTURE.md design rule 7).

use std::path::PathBuf;
use std::time::Duration;

use forge_core::output::{Note, NoteKind};
use forge_core::yaml::YamlError;

/// Where a configuration text comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Data embedded in Forge (its file name): a failure is Forge's.
    Embedded(&'static str),
    /// The person's file.
    File(PathBuf),
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Origin::Embedded(name) => write!(f, "Forge's embedded {name}"),
            Origin::File(path) => write!(f, "{}", path.display()),
        }
    }
}

/// Forge's embedded data or the person's selector configuration cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file exists but cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// The text is not strict YAML.
    #[error("{origin}: {source}")]
    Yaml {
        /// Where the text comes from.
        origin: Origin,
        /// Why.
        #[source]
        source: YamlError,
    },
    /// The YAML does not have the format's shape.
    #[error("{origin}: {message}")]
    Shape {
        /// Where the text comes from.
        origin: Origin,
        /// What is wrong.
        message: String,
    },
}

impl ConfigError {
    /// The one note for the person: a `config` note for their file, a `forge-failure` for Forge's own data.
    pub fn note(&self) -> Note {
        let kind = match self {
            ConfigError::Read { .. } => NoteKind::Config,
            ConfigError::Yaml { origin, .. } | ConfigError::Shape { origin, .. } => match origin {
                Origin::Embedded(_) => NoteKind::ForgeFailure,
                Origin::File(_) => NoteKind::Config,
            },
        };
        Note::new(kind, format!("the capability selector is off: {self}"))
    }
}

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

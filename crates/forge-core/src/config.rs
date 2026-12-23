//! Configuration files, one reader: a file of the person's (`<config>/<name>.yaml`, absent means the default) or data
//! embedded in Forge, as strict YAML of one shape.

use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::output::NoteKind;
use crate::yaml::YamlError;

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

/// A configuration cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file exists but cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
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
    /// The kind of its note: `config` for the person's file, `forge-failure` for Forge's own data.
    pub fn note_kind(&self) -> NoteKind {
        match self {
            ConfigError::Yaml { origin: Origin::Embedded(_), .. }
            | ConfigError::Shape { origin: Origin::Embedded(_), .. } => NoteKind::ForgeFailure,
            ConfigError::Read { .. } | ConfigError::Yaml { .. } | ConfigError::Shape { .. } => NoteKind::Config,
        }
    }
}

/// `text`, which comes from `origin`, as strict YAML of the shape `T`.
pub fn parse<T: DeserializeOwned>(text: &str, origin: &Origin) -> Result<T, ConfigError> {
    let value =
        crate::yaml::parse_strict(text).map_err(|source| ConfigError::Yaml { origin: origin.clone(), source })?;
    T::deserialize(value).map_err(|e| ConfigError::Shape { origin: origin.clone(), message: e.to_string() })
}

/// The person's file at `path`, with where it comes from; `None` when it does not exist.
pub fn read_optional<T: DeserializeOwned>(path: &Path) -> Result<Option<(T, Origin)>, ConfigError> {
    let text =
        crate::fs::read_optional_text(path).map_err(|source| ConfigError::Read { path: path.to_path_buf(), source })?;
    let Some(text) = text else { return Ok(None) };
    let origin = Origin::File(path.to_path_buf());
    Ok(Some((parse(&text, &origin)?, origin)))
}

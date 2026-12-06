//! How a tool's version is read (spec 06 `version`, 06.12–06.15, 06.28). The same type is the file's schema and
//! the model, its defaults applied.

use schemars::JsonSchema;
use serde::Deserialize;

/// Where the version is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum VersionFrom {
    /// The first `x.y[.z]` the tool prints when run with `args`.
    #[default]
    Output,
    /// The installed package's manifest, found from the executable's real path (06.15).
    Manifest,
}

/// What an uncovered version resolves to (06.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum Uncovered {
    /// It resolves; every operation call on it is refused with a note.
    #[default]
    Note,
    /// It resolves to `not-covered`.
    Absent,
}

fn version_args() -> Vec<String> {
    vec!["--version".to_owned()]
}

fn yes() -> bool {
    true
}

/// The `version` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VersionRead {
    /// Where it is read.
    #[serde(default)]
    pub from: VersionFrom,
    /// The words that print the version (`--version` by default).
    #[serde(default = "version_args")]
    pub args: Vec<String>,
    /// Whether the answer is kept in `<state>/facts/` while the executable's identity holds (06.12, 06.13); else
    /// it is asked once per run.
    #[serde(default = "yes")]
    pub cached: bool,
    /// What an uncovered version gives.
    #[serde(default)]
    pub uncovered: Uncovered,
}

impl Default for VersionRead {
    fn default() -> VersionRead {
        VersionRead { from: VersionFrom::Output, args: version_args(), cached: true, uncovered: Uncovered::Note }
    }
}

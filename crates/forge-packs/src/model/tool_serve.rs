//! The launch candidates of a tool's `serve` section (06.120, 06.123): one way each to obtain a file or command a
//! server needs, checked when the tool file is loaded. The same types are the file's schema and the model.

use forge_core::ids::ToolId;
use forge_core::version::Version;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use super::tool_reader::flag;
use crate::wire::True;

/// A version condition on a project's installed package: its major in `min`..=`max`, or `absent` when it is not
/// installed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageVersion {
    /// The ecosystem.
    pub ecosystem: String,
    /// The package.
    pub package: String,
    /// The lowest major.
    pub min: Option<u64>,
    /// The highest major.
    pub max: Option<u64>,
    /// Whether the condition also holds when the package is not installed.
    #[serde(default, deserialize_with = "flag")]
    #[schemars(with = "True")]
    pub absent: bool,
}

impl PackageVersion {
    /// Whether the condition holds on the installed version.
    pub fn holds(&self, installed: Option<&Version>) -> bool {
        match installed {
            None => self.absent,
            Some(v) => {
                let major = v.major();
                self.min.is_none_or(|m| major >= m) && self.max.is_none_or(|m| major <= m)
            }
        }
    }
}

/// Platform or architecture names: as Forge names them, or mapped to the release's names.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Names")]
enum NamesFile {
    List(Vec<String>),
    Map(IndexMap<String, String>),
}

/// Platform or architecture names a native candidate supports, as Forge names them, each with the release's name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "NamesFile")]
#[schemars(with = "NamesFile")]
pub struct Names(pub Vec<(String, String)>);

impl From<NamesFile> for Names {
    fn from(f: NamesFile) -> Names {
        match f {
            NamesFile::List(l) => Names(l.into_iter().map(|s| (s.clone(), s)).collect()),
            NamesFile::Map(m) => Names(m.into_iter().collect()),
        }
    }
}

impl Names {
    /// The release's name for Forge's `name`, if supported.
    pub fn release_name(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ToolCandidate {
    tool: String,
    file: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProjectCandidate {
    project: String,
    version: Option<PackageVersion>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NativeCandidate {
    native: String,
    platforms: Option<Names>,
    arches: Option<Names>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ScriptCandidate {
    script: String,
}

/// One way to obtain a file or command a server needs.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Candidate")]
enum CandidateFile {
    Tool(ToolCandidate),
    Project(ProjectCandidate),
    Native(NativeCandidate),
    Script(ScriptCandidate),
}

/// One way to obtain a file or command a server needs (06.123).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "CandidateFile")]
#[schemars(with = "CandidateFile")]
pub enum Candidate {
    /// A tool Forge resolves, and optionally a file of its install.
    Tool {
        /// The tool.
        tool: ToolId,
        /// A file relative to the install directory.
        file: Option<String>,
    },
    /// A file of the project (repository-relative, under the unit), with a condition on an installed package.
    Project {
        /// The file.
        path: String,
        /// The condition.
        version: Option<PackageVersion>,
    },
    /// A native binary of a package, on the platforms it supports.
    Native {
        /// The file template (`{platform}`, `{arch}`).
        native: String,
        /// Supported platforms.
        platforms: Option<Names>,
        /// Supported architectures.
        arches: Option<Names>,
    },
    /// A package's script, run by a runtime tool.
    Script {
        /// The script file.
        script: String,
    },
}

impl TryFrom<CandidateFile> for Candidate {
    type Error = forge_core::ids::IdError;

    fn try_from(f: CandidateFile) -> Result<Candidate, Self::Error> {
        Ok(match f {
            CandidateFile::Tool(c) => Candidate::Tool { tool: ToolId::parse(&c.tool)?, file: c.file },
            CandidateFile::Project(c) => Candidate::Project { path: c.project, version: c.version },
            CandidateFile::Native(c) => {
                Candidate::Native { native: c.native, platforms: c.platforms, arches: c.arches }
            }
            CandidateFile::Script(c) => Candidate::Script { script: c.script },
        })
    }
}

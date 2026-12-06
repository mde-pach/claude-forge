//! Forge's own pin of a tool (spec 06 `provision`, "Pin"): the single release of a tool that Forge supplies. The
//! file's form ([`ProvisionFile`]) gives a release or a package beside each other, and the executables default to
//! the tool's id; the loader turns it into the model [`Provision`] once, with its `expose.when` compiled.

use std::collections::BTreeMap;

use forge_core::hash::Sha256Hex;
use forge_core::ids::{ReleaseVersion, ToolId};
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::model::condition::{Condition, Plan};
use crate::wire::condition::Condition as WhenFile;

fn sha256<'de, D: Deserializer<'de>>(d: D) -> Result<Sha256Hex, D::Error> {
    Sha256Hex::parse(&String::deserialize(d)?).map_err(|e| serde::de::Error::custom(e.0))
}

fn sha256s<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Sha256Hex>, D::Error> {
    BTreeMap::<String, String>::deserialize(d)?
        .into_iter()
        .map(|(k, s)| Sha256Hex::parse(&s).map(|h| (k, h)).map_err(|e| serde::de::Error::custom(e.0)))
        .collect()
}

/// One platform's release asset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// The file name under the release URL (`{version}` substituted when downloading).
    pub file: String,
    /// Its sha256.
    #[serde(deserialize_with = "sha256")]
    #[schemars(with = "String", regex(pattern = r"^[0-9a-f]{64}$"))]
    pub sha256: Sha256Hex,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Release")]
pub(crate) struct ReleaseFile {
    #[schemars(regex(pattern = r"^https://.*/$"))]
    url: String,
    files: Option<Vec<String>>,
    #[schemars(extend("minProperties" = 1))]
    assets: IndexMap<String, Asset>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "PinPackage")]
pub(crate) struct PackageFile {
    from: String,
    name: String,
    binary: Option<String>,
    #[serde(default, deserialize_with = "sha256s")]
    #[schemars(with = "Option<IndexMap<String, String>>")]
    sha256: BTreeMap<String, Sha256Hex>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Expose")]
pub(crate) struct ExposeFile {
    pub(crate) when: WhenFile,
}

/// A manifest written into the tool directory before the installer runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallManifest")]
pub struct Manifest {
    /// Its file name.
    pub file: String,
    /// Its text.
    pub text: String,
}

/// The pinned runtime an installer installs on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallRuntime")]
pub struct Runtime {
    /// The runtime tool.
    pub name: String,
    /// Its version.
    pub version: String,
}

/// What an installer pin installs and how (`provision.installs`, 06.89).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installs {
    /// The ecosystem whose packages it installs.
    pub ecosystem: String,
    /// The installer's arguments.
    pub args: Vec<String>,
    /// Variables set for it.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variables removed for it.
    #[serde(default)]
    pub unset: Vec<String>,
    /// A manifest written into the tool directory first.
    pub manifest: Option<Manifest>,
    /// Where the installed executable is, under the tool directory.
    pub bin: String,
    /// A launcher written as `bin/<binary>` when the executable needs one.
    pub launch: Option<Vec<String>>,
    /// The pinned runtime it installs on.
    pub runtime: Option<Runtime>,
}

/// The `provision` section as a file writes it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Provision")]
pub(crate) struct ProvisionFile {
    #[serde(deserialize_with = "release_version")]
    #[schemars(with = "String")]
    pub(crate) version: ReleaseVersion,
    pub(crate) release: Option<ReleaseFile>,
    pub(crate) package: Option<PackageFile>,
    pub(crate) path: Option<Vec<String>>,
    pub(crate) expose: Option<ExposeFile>,
    pub(crate) installs: Option<Installs>,
}

fn release_version<'de, D: Deserializer<'de>>(d: D) -> Result<ReleaseVersion, D::Error> {
    ReleaseVersion::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// A release pin: `https://` assets checked against a sha256 per platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The directory URL, ending in `/` (`{version}` substituted).
    pub url: String,
    /// The executables taken out of the asset; the first is the tool's executable (the tool's id by default).
    pub files: Vec<String>,
    /// The assets, by platform key (`Darwin-arm64`, `Linux-x86_64-musl`, …).
    pub assets: BTreeMap<String, Asset>,
}

/// A package pin, installed by its ecosystem's installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The ecosystem (`pypi`, `npm`).
    pub ecosystem: String,
    /// The package's name.
    pub name: String,
    /// The executable it provides (the tool's id by default).
    pub binary: String,
    /// For a package repackaging an upstream binary: that binary's sha256 per platform (06.90).
    pub sha256: BTreeMap<String, Sha256Hex>,
}

/// Where a pin comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinSource {
    /// A release asset.
    Release(Release),
    /// A package.
    Package(Package),
}

/// Forge's own pin of a tool (bundled tools only).
#[derive(Debug, Clone)]
pub struct Provision {
    /// The tool it pins.
    pub tool: ToolId,
    /// The pinned version: the directory name, `{version}`, and compared.
    pub version: ReleaseVersion,
    /// Where it comes from.
    pub source: PinSource,
    /// The executables linked into `<cache>/path/<tool>/`.
    pub path: Vec<String>,
    /// What it installs, when it is an installer.
    pub installs: Option<Installs>,
    /// Where the pinned tool is put on the agent's PATH, at plan time (06.101); `None`: never exposed.
    pub expose: Option<Condition<Plan>>,
}

impl ProvisionFile {
    /// The pin's source, its executables defaulting to `tool`; `None` unless exactly one of `release` and
    /// `package` is given.
    pub(crate) fn source(&self, tool: &str) -> Option<PinSource> {
        match (&self.release, &self.package) {
            (Some(r), None) => Some(PinSource::Release(Release {
                url: r.url.clone(),
                files: r.files.clone().unwrap_or_else(|| vec![tool.to_owned()]),
                assets: r.assets.iter().map(|(k, a)| (k.clone(), a.clone())).collect(),
            })),
            (None, Some(p)) => Some(PinSource::Package(Package {
                ecosystem: p.from.clone(),
                name: p.name.clone(),
                binary: p.binary.clone().unwrap_or_else(|| tool.to_owned()),
                sha256: p.sha256.clone(),
            })),
            _ => None,
        }
    }
}

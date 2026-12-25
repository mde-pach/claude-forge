//! Forge's own pin of a tool (spec 06 `provision`, "Pin"): the single release of a tool that Forge supplies. The
//! file's form ([`ProvisionFile`]) gives a release or a package beside each other, the tool's own by default, and the
//! executables default to the tool's id; the loader turns it into the model [`Provision`] once, with its `expose`
//! compiled.

use std::collections::BTreeMap;

use forge_core::hash::Sha256Hex;
use forge_core::ids::{EcosystemId, ReleaseVersion, ToolId};
use forge_core::template::{Hole, Template, means, one_of};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use strum::VariantNames as _;

use crate::model::condition::{Condition, Plan};
use crate::model::holes::holes;
use crate::wire::condition::Condition as WhenFile;

holes! {
    /// What a release's address names.
    VersionHole {
        /// The pinned version.
        Version,
    }
    /// What the launcher of an installed package names (`provision.installs.launch`).
    LauncherHole {
        /// The installer's executable.
        Installer,
        /// The installed package's executable.
        Bin,
    }
    /// What names a pinned package (`provision.installs`, `serve.mcp.start.without_forge`).
    PackageHole {
        /// The package's name.
        Package,
        /// The pinned version.
        Version,
        /// The executable the package provides.
        Binary,
        /// The installer's runtime version.
        Runtime,
    }
}

/// What an installer pin's texts name (`provision.installs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallHole {
    /// The id of the tool being installed.
    Name,
    /// The pin's install directory.
    Dir,
    /// The installer's shared cache and runtimes.
    Tools,
    /// What names the package.
    Package(PackageHole),
}

impl Hole for InstallHole {
    fn parse(name: &str) -> Result<InstallHole, String> {
        match name {
            "name" => Ok(InstallHole::Name),
            "dir" => Ok(InstallHole::Dir),
            "tools" => Ok(InstallHole::Tools),
            other => match one_of(other) {
                Ok(hole) => Ok(InstallHole::Package(hole)),
                Err(only) => Err(format!("{only}, or {{name}}, {{dir}}, {{tools}}")),
            },
        }
    }

    // a manifest is a text in another language
    fn is_text(_before: &str, name: &str) -> bool {
        !means(name, PackageHole::VARIANTS.iter().copied().chain(["name", "dir", "tools"]))
    }

    const ESCAPED: bool = true;
}

/// One platform's release asset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// The file name under the release URL (`{version}` substituted when downloading).
    pub file: Template<VersionHole>,
    /// Its sha256.
    pub sha256: Sha256Hex,
}

/// A manifest written into the tool directory before the installer runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "InstallManifest")]
pub struct Manifest {
    /// Its file name.
    pub file: String,
    /// Its text.
    pub text: Template<InstallHole>,
}

/// What an installer pin installs and how (`provision.installs`, 06.89).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installs {
    /// The ecosystem whose packages it installs.
    #[schemars(with = "String")]
    pub ecosystem: EcosystemId,
    /// The installer's arguments.
    pub args: Vec<Template<InstallHole>>,
    /// Variables set for it.
    #[serde(default)]
    pub env: BTreeMap<String, Template<InstallHole>>,
    /// Variables removed for it.
    #[serde(default)]
    pub unset: Vec<String>,
    /// A manifest written into the tool directory first.
    pub manifest: Option<Manifest>,
    /// Where the installed executable is, under the tool directory.
    pub bin: Template<InstallHole>,
    /// A launcher written as `bin/<binary>` when the executable needs one.
    pub launch: Option<Vec<Template<LauncherHole>>>,
    /// The version of the runtime it installs on, pinned (`{runtime}`).
    pub runtime: Option<String>,
}

/// The `provision` section as a file writes it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Provision")]
pub(crate) struct ProvisionFile {
    #[serde(deserialize_with = "release_version")]
    #[schemars(with = "String")]
    pub(crate) version: ReleaseVersion,
    release: Option<Release>,
    /// The package it pins, by its ecosystem; without one or a release, the tool's (`packages`).
    #[schemars(with = "Option<BTreeMap<String, String>>")]
    package: Option<BTreeMap<EcosystemId, String>>,
    /// The executable the package provides.
    binary: Option<String>,
    #[serde(default)]
    sha256: BTreeMap<String, Sha256Hex>,
    pub(crate) path: Option<Vec<String>>,
    pub(crate) expose: Option<WhenFile>,
    pub(crate) installs: Option<Installs>,
}

fn release_version<'de, D: Deserializer<'de>>(d: D) -> Result<ReleaseVersion, D::Error> {
    ReleaseVersion::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// A release pin: `https://` assets checked against a sha256 per platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// The directory URL, ending in `/` (`{version}` substituted).
    #[schemars(regex(pattern = r"^https://.*/$"))]
    pub url: Template<VersionHole>,
    /// The executables taken out of the asset; the first is the tool's executable (the tool's id by default).
    #[serde(default)]
    pub files: Vec<String>,
    /// The assets, by platform key (`Darwin-arm64`, `Linux-x86_64-musl`, …).
    #[schemars(extend("minProperties" = 1))]
    pub assets: BTreeMap<String, Asset>,
}

/// A package pin, installed by its ecosystem's installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The ecosystem (`pypi`, `npm`).
    pub ecosystem: EcosystemId,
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
    /// The pin's source, its executables defaulting to `tool` and its package to the tool's one of `packages`; `None`
    /// when it is not one release or one package.
    pub(crate) fn source(&self, tool: &str, packages: Option<&BTreeMap<EcosystemId, String>>) -> Option<PinSource> {
        if let Some(mut release) = self.release.clone() {
            if release.files.is_empty() {
                release.files.push(tool.to_owned());
            }
            let alone = self.package.is_none() && self.binary.is_none() && self.sha256.is_empty();
            return alone.then_some(PinSource::Release(release));
        }
        let packages = self.package.as_ref().or(packages).filter(|p| p.len() == 1)?;
        let (ecosystem, name) = packages.first_key_value()?;
        Some(PinSource::Package(Package {
            ecosystem: ecosystem.clone(),
            name: name.clone(),
            binary: self.binary.clone().unwrap_or_else(|| tool.to_owned()),
            sha256: self.sha256.clone(),
        }))
    }
}

impl PackageHole {
    /// What it stands for: the package `p` pinned at `version`, installed by an installer that installs on `runtime`.
    pub fn value<'a>(self, p: &'a Package, version: &'a ReleaseVersion, runtime: Option<&'a str>) -> &'a str {
        match self {
            PackageHole::Package => &p.name,
            PackageHole::Version => version.as_str(),
            PackageHole::Binary => &p.binary,
            PackageHole::Runtime => runtime.unwrap_or_default(),
        }
    }
}

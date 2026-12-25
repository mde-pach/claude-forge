//! Forge's own pin of a tool (spec 06 `pin`, "Pin"): the single release of a tool that Forge supplies, a download of
//! its own release or its package; and, for a tool that installs packages, how it installs one (`installer`).

use std::collections::BTreeMap;

use forge_core::hash::Sha256Hex;
use forge_core::ids::{EcosystemId, ReleaseVersion, ToolId};
use forge_core::template::{Hole, Template, means, one_of};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use strum::VariantNames as _;

use crate::model::condition::{Condition, Plan};
use crate::model::holes::holes;
use crate::model::package::PackageOf;

holes! {
    /// What a pin's address names.
    VersionHole {
        /// The pinned version.
        Version,
    }
    /// What the launcher of an installed package names (`installer.launch`).
    LauncherHole {
        /// The installer's executable.
        Installer,
        /// Where the package's executable was installed.
        Path,
    }
    /// What names a pinned package (`installer`).
    PackageHole {
        /// The package's name.
        Package,
        /// The pinned version.
        Version,
        /// The name of the executable the package provides.
        Program,
    }
}

/// What the texts installing a package name (`installer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallHole {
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
            "dir" => Ok(InstallHole::Dir),
            "tools" => Ok(InstallHole::Tools),
            other => match one_of(other) {
                Ok(hole) => Ok(InstallHole::Package(hole)),
                Err(only) => Err(format!("{only}, or {{dir}}, {{tools}}")),
            },
        }
    }

    // a file's text is in another language
    fn is_text(_before: &str, name: &str) -> bool {
        !means(name, PackageHole::VARIANTS.iter().copied().chain(["dir", "tools"]))
    }

    const ESCAPED: bool = true;
}

/// The download for one platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// The file's name under `url`; `{version}` is the pinned version.
    pub file: Template<VersionHole>,
    /// Its checksum: a download that does not match is not installed.
    pub sha256: Sha256Hex,
}

/// For a tool that installs packages: how it installs one that Forge pins, away from the project's settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installer {
    /// The packages it installs: `pypi`, `npm`.
    #[schemars(with = "String")]
    pub ecosystem: EcosystemId,
    /// Its words to install one package in `{dir}`.
    pub args: Vec<Template<InstallHole>>,
    /// Variables set for it.
    #[serde(default)]
    pub env: BTreeMap<String, Template<InstallHole>>,
    /// Variables of the person's or the project's environment that it does not get.
    #[serde(default)]
    pub unset: Vec<String>,
    /// Files written in `{dir}` before it runs, by name.
    #[serde(default)]
    pub files: BTreeMap<String, Template<InstallHole>>,
    /// Where it puts the package's executable, in `{dir}`.
    pub program: Template<InstallHole>,
    /// The words that run that executable, when it does not run by itself.
    pub launch: Option<Vec<Template<LauncherHole>>>,
    /// The words that run a package's executable without Forge, its arguments following (10.32).
    pub run_once: Option<Vec<Template<PackageHole>>>,
}

/// The one release of the tool that Forge installs itself, when the project has none: its package, or a download.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Pin", extend("dependentRequired" = {"url": ["assets"], "assets": ["url"]}))]
pub(crate) struct PinFile {
    /// The release.
    #[serde(deserialize_with = "release_version")]
    #[schemars(with = "String")]
    pub(crate) version: ReleaseVersion,
    /// Where its downloads are, an `https://` address ending in `/`. Without it, the pin is the tool's `package`.
    #[schemars(regex(pattern = r"^https://.*/$"))]
    url: Option<Template<VersionHole>>,
    /// The download for each platform (`Darwin-arm64`, `Linux-x86_64-musl`, …).
    #[serde(default)]
    #[schemars(extend("minProperties" = 1))]
    assets: BTreeMap<String, Asset>,
    /// Executables that the tools Forge starts find by name.
    #[serde(default)]
    pub(crate) linked: Vec<String>,
}

fn release_version<'de, D: Deserializer<'de>>(d: D) -> Result<ReleaseVersion, D::Error> {
    ReleaseVersion::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// Where a pin comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinSource {
    /// Its own release: a download checked against a sha256 per platform.
    Release {
        /// The directory of the downloads.
        url: Template<VersionHole>,
        /// The download of each platform.
        assets: BTreeMap<String, Asset>,
    },
    /// The tool's package, installed by its ecosystem's installer.
    Package(PackageOf),
}

/// Forge's own pin of a tool (bundled tools only).
#[derive(Debug, Clone)]
pub struct Pin {
    /// The tool it pins.
    pub tool: ToolId,
    /// The pinned version: the directory name, `{version}`, and compared.
    pub version: ReleaseVersion,
    /// Where it comes from.
    pub source: PinSource,
    /// The name of its executable.
    pub program: String,
    /// The executables linked into `<cache>/path/<tool>/`.
    pub linked: Vec<String>,
    /// How it installs packages, when it does.
    pub installer: Option<Installer>,
    /// Where the pinned tool is put on the agent's PATH, at plan time (06.101); `None`: only where it is declared.
    pub on_path_when: Option<Condition<Plan>>,
}

impl Pin {
    /// The names of the executables an install of it holds: its own, and those it links.
    pub fn executables(&self) -> Vec<&str> {
        let linked = self.linked.iter().filter(|l| **l != self.program);
        std::iter::once(&self.program).chain(linked).map(String::as_str).collect()
    }
}

impl PinFile {
    /// Whether it is a download, not the tool's `package`.
    pub(crate) fn is_download(&self) -> bool {
        self.url.is_some()
    }

    /// Where the pin comes from: its downloads, else the tool's `package`; `None` with neither.
    pub(crate) fn source(&self, package: Option<&PackageOf>) -> Option<PinSource> {
        match &self.url {
            Some(url) => Some(PinSource::Release { url: url.clone(), assets: self.assets.clone() }),
            None => package.cloned().map(PinSource::Package),
        }
    }
}

impl PackageHole {
    /// What it stands for: the package named `package`, pinned at `version`, whose executable is `program`.
    pub fn value<'a>(self, package: &'a str, version: &'a ReleaseVersion, program: &'a str) -> &'a str {
        match self {
            PackageHole::Package => package,
            PackageHole::Version => version.as_str(),
            PackageHole::Program => program,
        }
    }
}

//! Where Forge's pinned tools come from (§17): an adapter's `provision` section (§16.2), only
//! the built-in packs'. The adapter of a tool Forge downloads says its version, where the
//! download is and each platform's sha256, or which package of which ecosystem it is, and, for
//! the tool that installs an ecosystem's packages (uv, Bun), how it does so:
//!
//! ```yaml
//! provision:
//!   release:
//!     url: "https://github.com/google/osv-scanner/releases/download/v{version}/"
//!     assets:
//!       Linux-x86_64: {file: "osv-scanner_linux_amd64", sha256: "160c…"}
//!       …
//! ```
//!
//! The built-in adapters' sections are indexed at build time (`$OUT_DIR/provision.rs`,
//! [`builtin_pins`]): forge-tools, the generic downloader and verifier, reads that table and
//! parses no pack. A local adapter may not have the section (§16.2: Forge downloads and runs
//! only what its own packs pin), which [`crate::adapter`] refuses when it loads.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::model::Ecosystem;

/// The section, as an adapter file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Provision {
    /// The pinned version; default: the adapter's `pinned`, else its `fallback`.
    #[serde(default)]
    pub version: Option<String>,
    /// A release download: an archive holding its executables, or the executable itself.
    #[serde(default)]
    pub release: Option<ReleaseSpec>,
    /// A package installed by the pinned tool that `installs` its ecosystem.
    #[serde(default)]
    pub package: Option<PackageSpec>,
    /// It installs an ecosystem's packages, for the pinned tools that are such packages.
    #[serde(default)]
    pub installs: Option<InstallsSpec>,
    /// Its executables Forge's PATH directory links to (§17.6): nothing else is there.
    #[serde(default)]
    pub path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseSpec {
    /// The directory of the assets, `https://`, ending in `/`; `{version}` is the version.
    pub url: String,
    /// The executables it keeps from the archive, the first the one it runs (default: the tool).
    #[serde(default)]
    pub files: Vec<String>,
    /// By platform key (`uname -s`-`uname -m`, `-musl` for a musl build).
    pub assets: IndexMap<String, AssetSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetSpec {
    /// Its file name below `url` (`{version}` is the version): a `.tar.gz`, a `.zip` or the
    /// executable.
    pub file: String,
    /// The file's sha256, lowercase hex, checked against the release's own checksums when pinned.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageSpec {
    pub from: Ecosystem,
    /// The package's name in its registry.
    pub name: String,
    /// The executable it runs (default: the tool).
    #[serde(default)]
    pub binary: Option<String>,
    /// When the package repackages an upstream binary: that binary's sha256 per platform,
    /// checked once it is installed.
    #[serde(default)]
    pub sha256: IndexMap<String, String>,
}

/// How a pinned tool installs a package of its ecosystem into a tool directory. In its texts:
/// `{dir}` the tool's directory, `{tools}` Forge's tools directory (the installers' shared
/// caches), `{name}` the tool, `{package}`, `{version}`, `{binary}` the package's, `{runtime}` the
/// runtime's version, `{installer}` this tool's executable, `{bin}` the installed executable.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstallsSpec {
    pub ecosystem: Ecosystem,
    /// Its arguments, run from the tool's directory.
    pub args: Vec<String>,
    /// Environment variables set for it (`UV_TOOL_DIR: "{dir}/env"`).
    #[serde(default)]
    pub env: IndexMap<String, String>,
    /// Environment variables taken away.
    #[serde(default)]
    pub unset: Vec<String>,
    /// A file written into the tool's directory before it runs.
    #[serde(default)]
    pub manifest: Option<ManifestSpec>,
    /// The executable it leaves, below the tool's directory.
    pub bin: String,
    /// The words of a launcher written as `bin/<binary>`, run in its place (a script its
    /// runtime runs); without them, `bin` is run itself.
    #[serde(default)]
    pub launch: Vec<String>,
    /// The runtime the packages run on, pinned with the tools (`forge.lock` names it).
    #[serde(default)]
    pub runtime: Option<RuntimeSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManifestSpec {
    /// Its file name (`package.json`).
    pub file: String,
    /// Its text, a template.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSpec {
    /// The runtime's name (`python`).
    pub name: String,
    /// Its version (`"3.12"`).
    pub version: String,
}

/// The platform keys every download and every repackaged binary covers.
pub const PLATFORMS: [&str; 4] = [
    "Linux-x86_64",
    "Linux-aarch64",
    "Darwin-arm64",
    "Darwin-x86_64",
];

impl Provision {
    /// The pinned version: its own, else `pinned`, else `fallback`.
    pub fn version_of<'a>(
        &'a self,
        pinned: Option<&'a str>,
        fallback: Option<&'a str>,
    ) -> Option<&'a str> {
        self.version.as_deref().or(pinned).or(fallback)
    }

    /// What is wrong with it beyond its fields' types.
    pub fn check(&self, pinned: Option<&str>, fallback: Option<&str>) -> Result<(), String> {
        let Some(v) = self.version_of(pinned, fallback) else {
            return Err("provision: no version (its own, pinned or fallback)".into());
        };
        if let (Some(own), Some(p)) = (&self.version, pinned.or(fallback))
            && own != p
        {
            return Err(format!("provision: version {own} is not the pin {p}"));
        }
        if !v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
            || v.is_empty()
        {
            return Err(format!("provision: version {v:?} is no version"));
        }
        let sha_ok = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        let covers = |keys: Vec<&String>, what: &str| -> Result<(), String> {
            match PLATFORMS.iter().find(|p| !keys.iter().any(|k| k == *p)) {
                Some(p) => Err(format!("provision: {what} has no {p}")),
                None => Ok(()),
            }
        };
        match (&self.release, &self.package) {
            (Some(r), None) => {
                if !r.url.starts_with("https://") || !r.url.ends_with('/') {
                    return Err("provision: release url is https:// and ends in /".into());
                }
                for (k, a) in &r.assets {
                    if !sha_ok(&a.sha256) {
                        return Err(format!("provision: {k}: sha256 is 64 lowercase hex digits"));
                    }
                    if a.file.is_empty() || a.file.contains('/') {
                        return Err(format!("provision: {k}: file is a file name"));
                    }
                }
                covers(r.assets.keys().collect(), "release")?;
                if r.files.iter().any(|f| f.is_empty() || f.contains('/')) {
                    return Err("provision: release files are file names".into());
                }
            }
            (None, Some(p)) => {
                for (k, s) in &p.sha256 {
                    if !sha_ok(s) {
                        return Err(format!("provision: {k}: sha256 is 64 lowercase hex digits"));
                    }
                }
                if !p.sha256.is_empty() {
                    covers(p.sha256.keys().collect(), "package sha256")?;
                }
                if p.binary
                    .as_deref()
                    .is_some_and(|b| b.is_empty() || b.contains('/'))
                {
                    return Err("provision: package binary is a file name".into());
                }
            }
            _ => return Err("provision: a release or a package".into()),
        }
        if let Some(i) = &self.installs {
            if i.args.is_empty() {
                return Err("provision: installs has no args".into());
            }
            if i.bin.starts_with('/') || i.bin.split('/').any(|s| s == "..") {
                return Err("provision: installs bin is below the tool's directory".into());
            }
            if i.manifest.as_ref().is_some_and(|m| m.file.contains('/')) {
                return Err("provision: installs manifest is a file name".into());
            }
        }
        // a release's files, or a package's executable (its `binary`, by default its name)
        let files: Vec<&str> = match (&self.release, &self.package) {
            (Some(r), _) if !r.files.is_empty() => r.files.iter().map(String::as_str).collect(),
            (_, Some(p)) => vec![p.binary.as_deref().unwrap_or(p.name.as_str())],
            _ => Vec::new(),
        };
        if let Some(p) = self.path.iter().find(|p| !files.contains(&p.as_str())) {
            return Err(format!(
                "provision: path {p} is none of the release's files or the package's executable"
            ));
        }
        Ok(())
    }
}

/// One pinned tool as `build.rs` indexed it: the built-in adapters' `provision`, `{version}`
/// filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    /// The tool (its adapter's), the cache directory's name (`tools/<tool>/<version>`).
    pub tool: &'static str,
    pub version: &'static str,
    pub source: Source,
    /// Its executables in Forge's PATH directory.
    pub path: &'static [&'static str],
    pub installs: Option<Installs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Release(Release),
    Package(Package),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    pub url: &'static str,
    /// The executables it keeps, the first the one it runs.
    pub files: &'static [&'static str],
    pub assets: &'static [Asset],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    pub platform: &'static str,
    pub file: &'static str,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Package {
    /// `pypi` or `npm`.
    pub ecosystem: &'static str,
    pub name: &'static str,
    pub binary: &'static str,
    /// The upstream binary's sha256 by platform; empty: the version only.
    pub sha256: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installs {
    pub ecosystem: &'static str,
    pub args: &'static [&'static str],
    pub env: &'static [(&'static str, &'static str)],
    pub unset: &'static [&'static str],
    /// `(file, text)`.
    pub manifest: Option<(&'static str, &'static str)>,
    pub bin: &'static str,
    pub launch: &'static [&'static str],
    /// `(name, version)`.
    pub runtime: Option<(&'static str, &'static str)>,
}

impl Pin {
    /// The asset for the first of `keys` it has.
    pub fn asset_for<S: AsRef<str>>(&self, keys: &[S]) -> Option<(&'static str, Asset)> {
        let Source::Release(r) = self.source else {
            return None;
        };
        keys.iter().find_map(|k| {
            r.assets
                .iter()
                .find(|a| a.platform == k.as_ref())
                .map(|a| (r.url, *a))
        })
    }
}

include!(concat!(env!("OUT_DIR"), "/provision.rs"));

/// The pinned tools whose executables Forge puts on the agent's PATH (their `provision.path`).
pub fn path_tools() -> Vec<&'static str> {
    BUILTIN_PINS
        .iter()
        .filter(|p| !p.path.is_empty())
        .map(|p| p.tool)
        .collect()
}

/// Every tool the built-in packs pin, by tool name.
pub fn builtin_pins() -> &'static [Pin] {
    BUILTIN_PINS
}

//! The one notation of a package (spec 02 Formats, "Package"): `npm:typescript <7`, `pypi:django >=5.0`.

use forge_core::ids::EcosystemId;
use forge_core::version::{Version, VersionRange};
use schemars::JsonSchema;
use serde::Deserialize;

/// A package as a pack file writes it: whose it is (an ecosystem, or a named dependency source), its name, and the
/// versions meant, when only some are.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline, description = "")]
pub struct Package {
    /// The ecosystem, or the dependency source.
    pub of: String,
    /// Its name; `*`: any package.
    pub name: String,
    /// The versions meant; `None`: any.
    pub range: Option<VersionRange>,
}

impl TryFrom<String> for Package {
    type Error = String;

    fn try_from(text: String) -> Result<Package, String> {
        let (package, range) = text.split_once(' ').map_or((text.as_str(), None), |(p, r)| (p, Some(r)));
        let (of, name) = package
            .split_once(':')
            .filter(|(of, name)| !of.is_empty() && !name.is_empty())
            .ok_or_else(|| format!("{text:?} is no package: write <ecosystem>:<name>, then its versions if some"))?;
        let range = range
            .map(|r| VersionRange::parse(r).map_err(|e| format!("the version range {r:?} does not parse: {e}")))
            .transpose()?;
        Ok(Package { of: of.to_owned(), name: name.to_owned(), range })
    }
}

impl std::fmt::Display for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.of, self.name)?;
        self.range.as_ref().map_or(Ok(()), |r| write!(f, " {r}"))
    }
}

/// A package of an ecosystem.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline, description = "")]
pub struct PackageOf {
    /// Its ecosystem.
    pub ecosystem: EcosystemId,
    /// Its name.
    pub name: String,
    /// The versions meant; `None`: any.
    pub range: Option<VersionRange>,
}

impl PackageOf {
    /// The one version it is meant at (`npm:typescript 5.9.3`), when it is.
    pub fn version(&self) -> Option<Version> {
        Version::parse(self.range.as_ref()?.as_str()).ok()
    }
}

impl TryFrom<String> for PackageOf {
    type Error = String;

    fn try_from(text: String) -> Result<PackageOf, String> {
        let Package { of, name, range } = Package::try_from(text)?;
        Ok(PackageOf { ecosystem: EcosystemId::parse(&of).map_err(|e| e.to_string())?, name, range })
    }
}

impl std::fmt::Display for PackageOf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.ecosystem, self.name)?;
        self.range.as_ref().map_or(Ok(()), |r| write!(f, " {r}"))
    }
}

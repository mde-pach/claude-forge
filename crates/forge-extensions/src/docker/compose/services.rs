//! Compose files' third-party services, and whether a project's tests use Testcontainers: what
//! `testcontainers-advice` and the `compose-services` setup action read.
//!
//! A third-party service is one the project runs from someone else's image (`image:` and no `build:`). It is a
//! dependency of a language's code where its image is a Testcontainers module's and that module's service pack of
//! the language is active (`python/postgres`: the Python code talks to PostgreSQL): a reverse proxy, an admin UI or
//! a database only another language's code uses is none. Testcontainers' modules by image and the languages whose
//! tests use it are the data [`DATA`].

use std::collections::BTreeMap;

use forge_core::pattern::Pattern;
use forge_core::relpath::name_of;
use forge_core::template::{Hole, Template, one_of};
use forge_sdk::files::FileView;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::support::ExtError;

/// The data this code reads.
pub(crate) const DATA: &str = "compose-services";

/// `data/compose-services.yaml`, merged from the `docker/compose` and `testcontainers` packs.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Data {
    /// Docker Compose's own: its default files and the images that are not dependencies.
    #[serde(default)]
    pub(super) compose: Compose,
    /// Testcontainers': its modules and the languages whose tests use it.
    #[serde(default)]
    pub(super) testcontainers: Testcontainers,
}

/// The files Docker Compose reads by default, and the images that run beside an application without being one of
/// its dependencies.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Compose {
    /// The files Compose reads by default, at a directory's top level.
    #[serde(default)]
    pub(super) files: Vec<String>,
}

/// An image by name: its repository's last segment, or its whole repository; with `contains`, only when the image
/// reference contains that text.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum Image {
    /// A name alone.
    Name(String),
    /// A name and a text the reference contains.
    Qualified {
        /// The name.
        name: String,
        /// The text the reference contains.
        #[serde(default)]
        contains: Option<String>,
    },
}

impl Image {
    fn name(&self) -> &str {
        match self {
            Image::Name(n) | Image::Qualified { name: n, .. } => n,
        }
    }

    fn contains(&self) -> Option<&str> {
        match self {
            Image::Name(_) => None,
            Image::Qualified { contains, .. } => contains.as_deref(),
        }
    }

    /// Whether the image reference `image` is this one.
    fn matches(&self, image: &str) -> bool {
        let repo = image_repository(image);
        let last = name_of(&repo);
        (self.name() == last || self.name() == repo) && self.contains().is_none_or(|c| image.contains(c))
    }
}

/// Testcontainers: its modules by the images they start, and the languages whose tests use it.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Testcontainers {
    /// Module → the images it starts (no image is two modules').
    #[serde(default)]
    pub(super) modules: BTreeMap<String, Vec<Image>>,
    /// The languages whose tests can use it.
    #[serde(default)]
    pub(super) languages: Vec<TestLanguage>,
}

/// A language whose tests can use Testcontainers.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TestLanguage {
    /// The language.
    pub(super) language: String,
    /// How the advice names it (`JS/TS`).
    pub(super) label: String,
    /// The package, as its registry names it, for the advice.
    pub(super) package: String,
    /// The role of its test files.
    pub(super) tests: String,
    /// The role of its test runners' setup files, also part of the suite.
    #[serde(default)]
    pub(super) setup: Option<String>,
    /// The ecosystem its packages are of (`pypi`, `npm`).
    pub(super) ecosystem: String,
    /// Dependency names (`@scope/*`: a scope's packages).
    pub(super) declares: Vec<String>,
    /// An import of it in a source file's text.
    pub(super) imports: Pattern,
    /// `imports` is matched line by line.
    #[serde(default)]
    pub(super) by_line: bool,
    /// The pack, with `{module}`, active where this language's code uses the module's service
    /// (`python/{module}`).
    pub(super) service_pack: Template<ServicePack>,
}

/// What `service_pack` holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub(super) enum ServicePack {
    Module,
}

impl Hole for ServicePack {
    fn parse(name: &str) -> Result<ServicePack, String> {
        one_of(name)
    }
}

impl TestLanguage {
    /// Whether a dependency name is one of its Testcontainers packages.
    pub(super) fn is_testcontainers(&self, name: &str) -> bool {
        self.declares.iter().any(|d| match d.strip_suffix('*') {
            Some(prefix) if prefix.ends_with('/') => name.starts_with(prefix),
            _ => d == name,
        })
    }
}

/// A Compose service that runs a third party's image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ComposeService {
    /// Its name.
    pub(super) name: String,
    /// Its image reference.
    pub(super) image: String,
}

/// The pack's section of `forge.yaml`'s `settings` (`docker/compose`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) struct Settings {
    /// Compose services that run from an image but that no test depends on.
    #[serde(default)]
    pub(super) not_dependencies: Vec<String>,
}

impl Data {
    /// The third-party services of the unit's compose files among `files`, each name once (an override file names
    /// the service again).
    pub(super) fn third_party_services(
        &self,
        unit: &FileView,
        files: &[String],
        settings: &Settings,
    ) -> Result<Vec<ComposeService>, ExtError> {
        let mut out: Vec<ComposeService> = Vec::new();
        for f in files {
            for s in services_of(&unit.read_text(f)?.unwrap_or_default(), settings) {
                if !out.iter().any(|x| x.name == s.name) {
                    out.push(s);
                }
            }
        }
        Ok(out)
    }

    /// The services of `services` `lang`'s code depends on, each with its module: those whose module's service pack
    /// of the language is among the unit's `active` packs.
    pub(super) fn used_by<'s>(
        &self,
        services: &'s [ComposeService],
        lang: &TestLanguage,
        active: &[String],
    ) -> Vec<(&'s ComposeService, String)> {
        services
            .iter()
            .filter_map(|s| {
                let module = self.module_of(&s.image)?;
                let pack = lang.service_pack.fill(|ServicePack::Module| module.into());
                active.contains(&pack).then(|| (s, module.to_owned()))
            })
            .collect()
    }

    /// The Testcontainers module a service's image is started by; `None` for any other (a generic container).
    pub(super) fn module_of(&self, image: &str) -> Option<&str> {
        self.testcontainers
            .modules
            .iter()
            .find(|(_, images)| images.iter().any(|i| i.matches(image)))
            .map(|(m, _)| m.as_str())
    }
}

/// The third-party services of a compose file's text: `image:` and no `build:`, not one the project's settings name
/// (`not_dependencies`). A file that does not parse has none.
fn services_of(text: &str, settings: &Settings) -> Vec<ComposeService> {
    let Some(doc) = forge_core::yaml::parse_lenient(text).ok().and_then(|d| d.into_iter().next()) else {
        return Vec::new();
    };
    let Some(services) = doc.get("services").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, s) in services {
        let s = merged(s);
        let Some(image) = s.get("image").and_then(Value::as_str) else {
            continue;
        };
        if s.contains_key("build") || settings.not_dependencies.contains(name) {
            continue;
        }
        out.push(ComposeService { name: name.clone(), image: image.to_owned() });
    }
    out
}

/// An image's repository: no registry host, tag or digest (`ghcr.io/acme/db:1@sha256:…` → `acme/db`), lower case.
fn image_repository(image: &str) -> String {
    let no_digest = image.split('@').next().unwrap_or(image);
    let mut parts: Vec<&str> = no_digest.split('/').collect();
    if parts.len() > 1 && (parts[0].contains('.') || parts[0].contains(':') || parts[0] == "localhost") {
        parts.remove(0);
    }
    let mut repo = parts.join("/");
    if let Some(i) = repo.rfind(':')
        && !repo[i..].contains('/')
    {
        repo.truncate(i);
    }
    repo.strip_prefix("library/").unwrap_or(&repo).to_lowercase()
}

/// A service's mapping with its `<<` merge keys applied (the service's own keys win).
fn merged(service: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(m) = service.as_object() else {
        return out;
    };
    let bases: Vec<&Value> = match m.get("<<") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    for b in bases {
        out.extend(merged(b));
    }
    for (k, v) in m {
        if k != "<<" {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

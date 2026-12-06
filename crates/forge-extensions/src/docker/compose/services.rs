//! Compose files' third-party services, and whether a project's tests use Testcontainers: what
//! `testcontainers-advice` and the `compose-services` setup action read.
//!
//! A third-party service is one the project runs from someone else's image (`image:` and no `build:`) that its code
//! depends on: a database, a broker, a cache. A reverse proxy, an admin UI or an observability stack also runs from
//! an image, but no test needs it. Which images are which, Testcontainers' modules by image and the languages whose
//! tests use it are the data [`DATA`].

use std::collections::BTreeMap;

use forge_sdk::version::{Requirement, requirements_lines};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::support::formats;
use crate::support::text::base_name;

/// The data this code reads.
pub(super) const DATA: &str = "compose-services";

/// `data/compose-services.yaml`, merged from the `docker/compose` and `testcontainers` packs.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Data {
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
    /// Images no test needs.
    #[serde(default)]
    pub(super) not_dependencies: Vec<Image>,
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
        let last = repo.rsplit('/').next().unwrap_or(&repo);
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
    pub(super) imports: String,
    /// `imports` is matched line by line.
    #[serde(default)]
    pub(super) by_line: bool,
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

impl Settings {
    /// The settings of a request's `settings` value (`null`: none).
    pub(super) fn of(value: Option<Settings>) -> Settings {
        value.unwrap_or_default()
    }
}

impl Data {
    /// The third-party services of a compose file's text: `image:` and no `build:`, not a non-dependency image, not
    /// one the project's settings name (`not_dependencies`). A file that does not parse has none.
    pub(super) fn third_party_services(&self, text: &str, settings: &Settings) -> Vec<ComposeService> {
        let Some(doc) = formats::yaml(text) else {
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
            if s.contains_key("build")
                || self.compose.not_dependencies.iter().any(|n| n.matches(image))
                || settings.not_dependencies.contains(name)
            {
                continue;
            }
            out.push(ComposeService { name: name.clone(), image: image.to_owned() });
        }
        out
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

/// The ecosystem whose manifest a packaging file is (`npm` for `package.json`, else `pypi`) and the dependency
/// names it declares; `None` for a file that declares none (a lock, a config) or does not parse.
pub(super) fn manifest_dependencies(path: &str, text: &str) -> Option<(&'static str, Vec<String>)> {
    let name = base_name(path);
    match name {
        "package.json" => {
            let doc = formats::jsonc(text)?;
            let names = ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"]
                .iter()
                .filter_map(|k| doc.get(*k).and_then(Value::as_object))
                .flat_map(|m| m.keys().cloned())
                .collect();
            Some(("npm", names))
        }
        "pyproject.toml" => Some(("pypi", pyproject_names(&formats::toml(text)?))),
        "Pipfile" => {
            let doc = formats::toml(text)?;
            let names = ["packages", "dev-packages"]
                .iter()
                .filter_map(|k| doc.get(*k).and_then(Value::as_object))
                .flat_map(|m| m.keys().cloned())
                .collect();
            Some(("pypi", names))
        }
        n if n.starts_with("requirements") => {
            Some(("pypi", requirements_lines(text).into_iter().map(|r| r.name).collect()))
        }
        _ => None,
    }
}

/// The items of a list of requirements, or of every list of a table of them.
fn lists(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Object(m)) => m.values().flat_map(|x| x.as_array().into_iter().flatten()).collect(),
        _ => Vec::new(),
    }
}

/// The dependency names a `pyproject.toml` declares: PEP 621's dependencies and extras, dependency groups, uv's
/// and PDM's dev dependencies, Poetry's dependency tables.
fn pyproject_names(doc: &Value) -> Vec<String> {
    let mut reqs: Vec<&Value> = Vec::new();
    reqs.extend(lists(doc.pointer("/project/dependencies")));
    reqs.extend(lists(doc.pointer("/project/optional-dependencies")));
    reqs.extend(lists(doc.get("dependency-groups")));
    reqs.extend(lists(doc.pointer("/tool/uv/dev-dependencies")));
    reqs.extend(lists(doc.pointer("/tool/pdm/dev-dependencies")));
    let mut out: Vec<String> =
        reqs.into_iter().filter_map(Value::as_str).filter_map(Requirement::parse).map(|r| r.name).collect();
    let poetry = doc.pointer("/tool/poetry");
    let mut tables: Vec<&Value> =
        ["dependencies", "dev-dependencies"].iter().filter_map(|k| poetry.and_then(|p| p.get(*k))).collect();
    if let Some(groups) = poetry.and_then(|p| p.get("group")).and_then(Value::as_object) {
        tables.extend(groups.values().filter_map(|g| g.get("dependencies")));
    }
    out.extend(tables.into_iter().filter_map(Value::as_object).flat_map(|m| m.keys().cloned()));
    out
}

//! Compose files' third-party services, and whether a project's tests use Testcontainers: what
//! `docker/compose/tests-use-testcontainers` and the test checks' Docker check ask (§10).
//!
//! A third-party service is one the project runs from someone else's image (`image:` and no
//! `build:`) that its code depends on: a database, a broker, a cache. A reverse proxy, an admin
//! UI or an observability stack also runs from an image, but no test needs it: the ecosystem
//! data's `compose.not_dependencies` (`packs/docker/compose/ecosystem.yaml`) lists those, and
//! `forge.yaml` `docker.compose.not-dependencies` names a project's own. Testcontainers' modules
//! and the languages whose tests use it are `testcontainers:` there
//! (`packs/testcontainers/ecosystem.yaml`).

use std::path::Path;

use forge_packs::ecosystem::{Image, TestLanguage};
use serde_json::Value;

/// An image's repository: no registry host, tag or digest (`ghcr.io/acme/db:1@sha256:…` →
/// `acme/db`), lower case.
pub fn image_repository(image: &str) -> String {
    let no_digest = image.split('@').next().unwrap_or(image);
    let mut parts: Vec<&str> = no_digest.split('/').collect();
    if parts.len() > 1 {
        let first = parts[0];
        if first.contains('.') || first.contains(':') || first == "localhost" {
            parts.remove(0);
        }
    }
    let mut repo = parts.join("/");
    // the tag is after the last ':' of the last segment
    if let Some(i) = repo.rfind(':')
        && !repo[i..].contains('/')
    {
        repo.truncate(i);
    }
    let repo = repo.strip_prefix("library/").unwrap_or(&repo).to_string();
    repo.to_lowercase()
}

/// Whether an image matches an entry: its repository's last segment, or its whole repository,
/// is the entry's name (and the reference contains its `contains`).
pub fn image_matches(entry: &Image, image: &str) -> bool {
    let repo = image_repository(image);
    let last = repo.rsplit('/').next().unwrap_or(&repo);
    (entry.name() == last || entry.name() == repo)
        && entry.contains().is_none_or(|c| image.contains(c))
}

/// Whether an image runs beside an application without being one of its dependencies.
pub fn is_non_dependency_image(image: &str) -> bool {
    forge_packs::ecosystem::builtin()
        .compose
        .not_dependencies
        .iter()
        .any(|n| image_matches(n, image))
}

/// A compose service that runs a third party's image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposeService {
    pub name: String,
    pub image: String,
}

/// A service's mapping with its `<<` merge keys applied (the service's own keys win).
fn merged(service: &Value) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    let Some(m) = service.as_object() else {
        return out;
    };
    let bases: Vec<&Value> = match m.get("<<") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    for b in bases {
        for (k, v) in merged(b) {
            out.insert(k, v);
        }
    }
    for (k, v) in m {
        if k != "<<" {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The third-party services of a compose file's text: `image:` and no `build:`, not a
/// [non-dependency image](is_non_dependency_image), not named in `excluded`. A file that does
/// not parse has none.
pub fn third_party_services(text: &str, excluded: &[String]) -> Vec<ComposeService> {
    let Ok(doc) = parse_yaml(text) else {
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
        if s.contains_key("build") || is_non_dependency_image(image) || excluded.contains(name) {
            continue;
        }
        out.push(ComposeService {
            name: name.clone(),
            image: image.to_string(),
        });
    }
    out
}

/// YAML with anchors and aliases resolved (compose files use them), as a JSON value.
fn parse_yaml(text: &str) -> Result<Value, String> {
    use saphyr::{LoadableYamlNode, YamlOwned};
    fn json(y: YamlOwned) -> Value {
        use saphyr::ScalarOwned;
        match y {
            YamlOwned::Value(s) => match s {
                ScalarOwned::Null => Value::Null,
                ScalarOwned::Boolean(b) => Value::Bool(b),
                ScalarOwned::Integer(i) => Value::from(i),
                ScalarOwned::FloatingPoint(f) => {
                    serde_json::Number::from_f64(f.into_inner()).map_or(Value::Null, Value::Number)
                }
                ScalarOwned::String(s) => Value::String(s),
            },
            YamlOwned::Sequence(s) => Value::Array(s.into_iter().map(json).collect()),
            YamlOwned::Mapping(m) => Value::Object(
                m.into_iter()
                    .map(|(k, v)| {
                        let key = match json(k) {
                            Value::String(s) => s,
                            other => other.to_string(),
                        };
                        (key, json(v))
                    })
                    .collect(),
            ),
            YamlOwned::Tagged(_, inner) => json(*inner),
            YamlOwned::Representation(s, _, _) => Value::String(s),
            _ => Value::Null,
        }
    }
    let docs = YamlOwned::load_from_str(text).map_err(|e| e.to_string())?;
    Ok(docs.into_iter().next().map_or(Value::Null, json))
}

/// The languages whose tests can use Testcontainers, in order.
pub fn test_languages() -> &'static [TestLanguage] {
    &forge_packs::ecosystem::builtin().testcontainers.languages
}

/// Whether a dependency name is one of the language's Testcontainers packages (`@scope/*`: a
/// package of that scope).
fn is_testcontainers(lang: &TestLanguage, name: &str) -> bool {
    lang.declares.iter().any(|d| match d.strip_suffix('*') {
        Some(prefix) if prefix.ends_with('/') => name.starts_with(prefix),
        _ => *d == name,
    })
}

/// Whether `path` is a manifest of the language's ecosystem (a dependency source's file, in
/// any directory).
pub fn is_manifest(path: &str, lang: &TestLanguage) -> bool {
    crate::deps::manifest_ecosystem(path) == Some(lang.ecosystem.clone())
}

/// Whether a manifest's text (`path`: its path, any directory) declares Testcontainers for
/// `lang`.
pub fn declares_testcontainers(path: &str, text: &str, lang: &TestLanguage) -> bool {
    if !is_manifest(path, lang) {
        return false;
    }
    let data = forge_packs::ecosystem::builtin();
    let name = path.rsplit('/').next().unwrap_or(path);
    // the source's files are relative to a package: the path's tail that one of them reads
    let rel = path
        .match_indices('/')
        .map(|(i, _)| &path[i + 1..])
        .chain(std::iter::once(path))
        .find(|p| data.dependencies.iter().any(|s| crate::deps::reads(s, p)))
        .unwrap_or(name);
    let Some(doc) = crate::deps::parse_manifest(rel, text) else {
        return false;
    };
    crate::deps::declared_with(data, rel, &doc)
        .keys()
        .any(|k| is_testcontainers(lang, k))
}

/// Whether a source file's text imports Testcontainers in `lang` (its `imports` expression,
/// line by line when it says so).
pub fn imports_testcontainers(text: &str, lang: &TestLanguage) -> bool {
    let Ok(re) = regex::Regex::new(&lang.imports) else {
        return false;
    };
    if lang.by_line {
        text.lines().any(|l| re.is_match(l))
    } else {
        re.is_match(text)
    }
}

/// The Compose files Docker Compose reads by default, at a directory's top level.
pub fn compose_files() -> &'static [String] {
    &forge_packs::ecosystem::builtin().compose.files
}

/// An image reference's name: its repository's last segment (`docker.io/bitnami/postgresql:17`
/// → `postgresql`).
pub fn image_name(image: &str) -> String {
    let repo = image_repository(image);
    repo.rsplit('/').next().unwrap_or(&repo).to_string()
}

/// The third-party services of `dir`'s default Compose files ([`compose_files`]), as
/// [`third_party_services`] reads each: what `forge apply`'s Testcontainers offer (§3.5) adds
/// modules for. `excluded`: service names the project says are not dependencies.
pub fn dependency_services(dir: &Path, excluded: &[String]) -> Vec<ComposeService> {
    compose_files()
        .iter()
        .filter_map(|f| std::fs::read_to_string(dir.join(f)).ok())
        .flat_map(|text| third_party_services(&text, excluded))
        .collect()
}

/// What a dependency service is, as Testcontainers names its modules (`postgres`, `redis` …:
/// `testcontainers.modules` in the ecosystem data); `None` for any other (a generic container).
pub fn service_kind(image: &str) -> Option<&'static str> {
    forge_packs::ecosystem::builtin()
        .testcontainers
        .modules
        .iter()
        .find(|(_, images)| images.iter().any(|i| image_matches(i, image)))
        .map(|(kind, _)| kind.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repositories() {
        assert_eq!(image_repository("postgres:17"), "postgres");
        assert_eq!(
            image_repository("docker.io/library/redis:7@sha256:ab"),
            "redis"
        );
        assert_eq!(image_repository("ghcr.io/acme/db:1"), "acme/db");
        assert_eq!(image_repository("localhost:5000/nginx"), "nginx");
        assert!(is_non_dependency_image("nginx:1.27-alpine"));
        assert!(is_non_dependency_image("jaegertracing/all-in-one:1.60"));
        assert!(is_non_dependency_image("dpage/pgadmin4"));
        assert!(is_non_dependency_image(
            "otel/opentelemetry-collector-contrib:0.110.0"
        ));
        assert!(!is_non_dependency_image("postgres:17"));
        assert!(!is_non_dependency_image("bitnami/kafka:3.8"));
        assert!(!is_non_dependency_image("acme/all-in-one"));
    }

    #[test]
    fn third_party_services_of_a_compose_file() {
        let text = "x-db: &db\n  image: postgres:17\nservices:\n  api:\n    build: .\n    image: acme/api\n  db:\n    <<: *db\n  cache:\n    image: redis:7\n  proxy:\n    image: nginx:1.27\n  queue:\n    image: rabbitmq:4\n";
        let names: Vec<String> = third_party_services(text, &["queue".into()])
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["db", "cache"]);
        assert!(third_party_services("services: [", &[]).is_empty());
    }

    #[test]
    fn declarations_and_imports() {
        let lang = |n: &str| test_languages().iter().find(|l| l.language == n).unwrap();
        let (python, ts) = (lang("python"), lang("typescript"));
        assert!(declares_testcontainers(
            "pyproject.toml",
            "[dependency-groups]\ndev = [\"testcontainers[postgres]>=4.8\"]\n",
            python
        ));
        assert!(declares_testcontainers(
            "svc/requirements/test.txt",
            "testcontainers==4.8.0\n",
            python
        ));
        assert!(!declares_testcontainers(
            "pyproject.toml",
            "[project]\nname = \"x\"\ndependencies = [\"psycopg\"]\n",
            python
        ));
        assert!(declares_testcontainers(
            "package.json",
            r#"{"devDependencies":{"@testcontainers/postgresql":"^10.13.0"}}"#,
            ts
        ));
        assert!(!declares_testcontainers(
            "pyproject.toml",
            r#"{"devDependencies":{"testcontainers":"^10.13.0"}}"#,
            ts
        ));
        assert!(imports_testcontainers(
            "import pytest\nfrom testcontainers.postgres import PostgresContainer\n",
            python
        ));
        assert!(!imports_testcontainers(
            "# testcontainers later\nimport os\n",
            python
        ));
        assert!(imports_testcontainers(
            "import { PostgreSqlContainer } from \"@testcontainers/postgresql\";\n",
            ts
        ));
        assert!(imports_testcontainers(
            "const { GenericContainer } = require('testcontainers');\n",
            ts
        ));
        assert!(!imports_testcontainers(
            "import x from \"testcontainers-ish\";\n",
            ts
        ));
        let setup = forge_packs::glob::Globs::new(&forge_packs::roles::default_patterns(
            forge_packs::roles::builtin(),
            "js-test-setup",
        ));
        assert!(setup.matches("vitest.setup.ts"));
        assert!(setup.matches("jest.setup.unit.mjs"));
        assert!(setup.matches("test/setup.ts"));
        assert!(setup.matches("tests/e2e/setup.ts"));
        assert!(setup.matches("src/setupTests.ts"));
        assert!(!setup.matches("src/setup.ts"));
        assert!(!setup.matches("vitest.config.ts"));
    }

    #[test]
    fn dependency_services_leave_out_built_and_surrounding_ones() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("compose.yaml"),
            "services:\n  app:\n    build: .\n    image: shop:dev\n  db:\n    image: postgres:17\n  cache:\n    image: docker.io/library/redis:7-alpine\n  proxy:\n    image: nginx:1.27\n  ui:\n    image: dpage/pgadmin4\n  mail:\n    image: axllent/mailpit\n  search:\n    image: docker.elastic.co/elasticsearch/elasticsearch:8.15.0\n",
        )
        .unwrap();
        let names: Vec<String> = dependency_services(d.path(), &["search".into()])
            .into_iter()
            .map(|s| s.name)
            .collect();
        // a mail catcher (mailpit) is a service the code sends to: a dependency
        assert_eq!(names, ["db", "cache", "mail"]);
        assert_eq!(
            service_kind("docker.io/library/redis:7-alpine"),
            Some("redis")
        );
        assert_eq!(
            service_kind("mcr.microsoft.com/mssql/server:2022-latest"),
            Some("mssql")
        );
        assert_eq!(service_kind("ghcr.io/acme/thing:1"), None);
        assert_eq!(image_name("bitnami/postgresql@sha256:abc"), "postgresql");
    }
}

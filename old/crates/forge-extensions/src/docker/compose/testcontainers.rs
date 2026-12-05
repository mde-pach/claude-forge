//! Tests and the third-party services they need: `forge_testcontainers_advice`
//! (docker/compose/tests-use-testcontainers, under `forge_advise`).

use std::path::Path;

use super::services::{
    ComposeService, DATA, Data, declares_testcontainers, imports_testcontainers, is_manifest,
};
use crate::support::cx::Cx;
use forge_core::Report;

/// The compose services `forge.yaml` says are not dependencies (`docker.compose.not-dependencies`).
fn not_dependencies(root: &Path) -> Vec<String> {
    forge_packs::load_project_config(root)
        .ok()
        .flatten()
        .map(|c| not_dependencies_of(&c))
        .unwrap_or_default()
}

/// The docker/compose pack's setting `docker.compose.not-dependencies` of a forge.yaml.
pub fn not_dependencies_of(config: &forge_packs::model::ProjectConfig) -> Vec<String> {
    config
        .setting("docker")
        .and_then(|d| d.pointer("/compose/not-dependencies"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// `forge_testcontainers_advice`: where the repository has tests and a compose file runs a
/// third-party service, each language whose tests exist (the builtin data's
/// `testcontainers.languages`) declares Testcontainers as a dependency and its test suite
/// imports it (a file of its tests' role, or of its setup role: a vitest/jest/bun setup file).
/// One line per language that does not, at the first of the check's files (a test file the turn
/// touched).
pub fn advice(cx: &Cx<'_>, _args: &[String]) -> Report {
    let data: Data = match cx.data(DATA) {
        Ok(d) => d,
        Err(r) => return r,
    };
    let mut r = Report::default();
    let files = cx.repo_files(&[]);
    let files: Vec<&String> = files
        .iter()
        .filter(|f| !forge_detect::facts::is_vendored(f))
        .collect();
    let excluded = not_dependencies(cx.root());
    let mut services: Vec<ComposeService> = Vec::new();
    for f in files.iter().filter(|f| cx.role("compose", f)) {
        for s in data.third_party_services(&cx.now(f).unwrap_or_default(), &excluded) {
            if !services.iter().any(|x| x.name == s.name) {
                services.push(s);
            }
        }
    }
    if services.is_empty() {
        return r;
    }
    let at = cx.change_files().into_iter().next();
    for lang in &data.testcontainers.languages {
        let tests: Vec<&&String> = files.iter().filter(|f| cx.role(&lang.tests, f)).collect();
        if tests.is_empty() {
            continue;
        }
        let declared = files
            .iter()
            .filter(|f| is_manifest(f, lang))
            .any(|f| declares_testcontainers(f, &cx.now(f).unwrap_or_default(), lang));
        let suite = tests.iter().map(|f| f.as_str()).chain(
            files
                .iter()
                .filter(|f| lang.setup.as_ref().is_some_and(|r| cx.role(r, f)))
                .map(|f| f.as_str()),
        );
        let imported = declared
            && suite
                .into_iter()
                .any(|f| imports_testcontainers(&cx.now(f).unwrap_or_default(), lang));
        if declared && imported {
            continue;
        }
        let list = services
            .iter()
            .map(|s| format!("{} ({})", s.name, s.image))
            .collect::<Vec<_>>()
            .join(", ");
        let missing = if declared {
            "no test, conftest.py or test setup file imports it"
        } else {
            "it is not a declared test dependency"
        };
        let msg = format!(
            "The {} tests run beside the compose services {list} without Testcontainers ({}: {missing}). Start each service a test needs with Testcontainers from the tests (a fixture or setup file) instead of relying on a running compose stack, and declare it as a test dependency",
            lang.label, lang.package
        );
        r.findings.push(match &at {
            Some(p) => cx.at_line(p, 0, msg),
            None => cx.error(msg),
        });
    }
    r
}

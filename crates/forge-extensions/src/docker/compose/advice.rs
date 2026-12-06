//! `testcontainers-advice`: where a compose file runs a third-party service, each language whose tests exist (the
//! data's `testcontainers.languages`) declares Testcontainers as a dependency and its test suite imports it (a file
//! of its tests' role, or of its setup role: a vitest/jest/bun setup file). One candidate per language that does
//! not, at the first of the run's files (a test file the change touched).
//!
//! The services `forge.yaml` names in the pack's `not-dependencies` setting do not count.

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Location, Nowhere};
use forge_sdk::{Registry, kind};
use regex::Regex;

use super::services::{ComposeService, DATA, Data, Settings, TestLanguage, manifest_dependencies};
use crate::support::{Answer, Call, ExtError, candidate, respond};

/// The role of compose files.
const COMPOSE: &str = "compose";

/// The umbrella role of the packaging files (the manifests that declare dependencies).
const PACKAGING: &str = "packaging-files";

/// Registers `testcontainers-advice`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("testcontainers-advice", |req, ports| respond(req, ports, check)).data::<Data>(DATA);
}

/// Whether a language's tests use Testcontainers, and if not, why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Declared and imported.
    Used,
    /// Not a declared dependency.
    Undeclared,
    /// Declared, imported by no test or setup file.
    NotImported,
}

fn check(call: &Call<'_>) -> Answer {
    let data: Data = call.data(DATA)?;
    let settings = call.req.settings::<Option<Settings>>()?.unwrap_or_default();
    let mut services: Vec<ComposeService> = Vec::new();
    for f in call.role(COMPOSE)? {
        for s in data.third_party_services(&call.read(f)?.unwrap_or_default(), &settings) {
            if !services.iter().any(|x| x.name == s.name) {
                services.push(s);
            }
        }
    }
    if services.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let list = services.iter().map(|s| format!("{} ({})", s.name, s.image)).collect::<Vec<_>>().join(", ");
    let mut found = Vec::new();
    for lang in &data.testcontainers.languages {
        let tests = call.role(&lang.tests)?;
        if tests.is_empty() {
            continue;
        }
        let why = match usage(call, lang, tests)? {
            Use::Used => continue,
            Use::Undeclared => "it is not a declared test dependency",
            Use::NotImported => "no test, conftest.py or test setup file imports it",
        };
        let message = format!(
            "The {} tests run beside the compose services {list} without Testcontainers ({}: {why}). Start each service a test needs with Testcontainers from the tests (a fixture or setup file) instead of relying on a running compose stack, and declare it as a test dependency",
            lang.label, lang.package
        );
        found.push(at_first(call, message));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The candidate at the first of the run's files, else nowhere.
fn at_first(call: &Call<'_>, message: String) -> Candidate {
    match call.files().first() {
        Some(f) => call.at_file(f, message),
        None => candidate(Location::Nowhere(Nowhere::Nowhere), message, call.severity()),
    }
}

/// Whether `lang`'s suite (its `tests` and setup files) uses Testcontainers.
fn usage(call: &Call<'_>, lang: &TestLanguage, tests: &[String]) -> Result<Use, ExtError> {
    let mut declared = false;
    for f in call.role(PACKAGING)? {
        let Some(text) = call.read(f)? else { continue };
        if let Some((eco, names)) = manifest_dependencies(f, &text)
            && eco == lang.ecosystem
            && names.iter().any(|n| lang.is_testcontainers(n))
        {
            declared = true;
            break;
        }
    }
    if !declared {
        return Ok(Use::Undeclared);
    }
    let imports = Regex::new(&lang.imports).map_err(|e| ExtError::Unusable {
        what: format!("the data {DATA}'s imports of {}", lang.language),
        why: e.to_string(),
    })?;
    let setup = match &lang.setup {
        Some(role) => call.role(role)?,
        None => &[],
    };
    for f in tests.iter().chain(setup) {
        let text = call.read(f)?.unwrap_or_default();
        let hit = if lang.by_line { text.lines().any(|l| imports.is_match(l)) } else { imports.is_match(&text) };
        if hit {
            return Ok(Use::Used);
        }
    }
    Ok(Use::NotImported)
}

//! `Selector`: the real capability selector for a test (chapter 05, "the selector"). No fake: the test's Forge talks
//! to the service the shipped selector configuration names (`crates/forge-capabilities/data/selector.yaml`), with
//! the key read from the variable that configuration names (`key_variable`) in the test process's environment.
//!
//! A test that needs it and finds no key FAILS, saying which variable to set; it is never skipped. Answers `forge
//! pack test` gets are kept under the cache root (`<cache>/selector/<request hash>.json`, 05.64), which every test
//! shares ([`crate::paths::shared_cache`]): a rerun with the same inputs costs no call.

use std::fs;
use std::path::PathBuf;

use crate::paths;
use crate::project::Project;
use crate::run::Run;

/// The selector configuration Forge ships, relative to the workspace root.
pub const SHIPPED_CONFIG: &str = "crates/forge-capabilities/data/selector.yaml";

/// The real selector, with the key from the test environment.
pub struct Selector {
    variable: String,
    key: String,
}

impl std::fmt::Debug for Selector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key.
        write!(f, "Selector {{ variable: {} }}", self.variable)
    }
}

/// A value of the shipped selector configuration (`<field>: <value>` at the top level).
#[track_caller]
pub fn shipped(field: &str) -> String {
    let path = shipped_config_path();
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read the shipped selector configuration {}: {e}", path.display()));
    text.lines()
        .find_map(|line| {
            line.strip_prefix(&format!("{field}:"))
                .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string())
        })
        .unwrap_or_else(|| panic!("{} has no `{field}`", path.display()))
}

/// The shipped selector configuration's path.
pub fn shipped_config_path() -> PathBuf {
    paths::workspace_root().join(SHIPPED_CONFIG)
}

impl Selector {
    /// The real selector. Panics, failing the test, when the key variable the shipped configuration names is unset
    /// or empty in the test environment.
    #[track_caller]
    pub fn real() -> Selector {
        let variable = shipped("key_variable");
        let key = std::env::var(&variable).ok().filter(|v| !v.trim().is_empty());
        match key {
            Some(key) => Selector { variable, key },
            None => panic!(
                "this test asks the real capability selector ({}), and ${variable} is not set.\n\
                 Set {variable} to a selector key in the environment that runs the tests (the variable is the \
                 `key_variable` of {SHIPPED_CONFIG}). The tests never fake the selector and never skip; answers \
                 are kept under the shared cache, so a rerun costs no call.",
                shipped("endpoint")
            ),
        }
    }

    /// The variable the key is read from.
    pub fn variable(&self) -> &str {
        &self.variable
    }

    /// Gives `p`'s Forge the key: the variable is set for every later run of the project (as a person's shell
    /// would have it), so `forge apply --user` reads it (05.39).
    pub fn key_for(&self, p: &Project) -> &Self {
        p.env(&self.variable, &self.key);
        self
    }

    /// Consents on `p`'s machine to the shipped selector with the key: `forge apply --user --yes
    /// --capability-selector`, the key in apply's environment (05.37, 05.39). Returns apply's run, which must
    /// succeed.
    #[track_caller]
    pub fn consent(&self, p: &Project) -> Run {
        self.key_for(p);
        let run = p
            .forge_cmd()
            .args(["apply", "--user", "--yes", "--capability-selector"])
            .run();
        run.success();
        assert!(
            p.selector_dir().join("consent").exists() && p.selector_dir().join("key").exists(),
            "apply --user --capability-selector stored no consent or key in {}\n{run:?}",
            p.selector_dir().display()
        );
        run
    }

    /// A project on a machine that consented to the real selector, its packs applied: `pack`s are written,
    /// committed, and `forge apply --yes` runs after consent.
    #[track_caller]
    pub fn project(&self, packs: &[crate::Pack]) -> Project {
        let p = Project::new();
        p.file("README.txt", "A test project.\n");
        for pack in packs {
            p.pack(pack);
        }
        p.commit("init");
        self.consent(&p);
        p.forge(["apply", "--yes"]).success();
        p.commit("apply");
        p
    }
}

/// Writes a selector configuration `<config>/selector.yaml` (05.47) that replaces the shipped one: the shipped
/// protocol and model, `endpoint`, the key read from `key_variable`, and `timeout_ms`.
#[track_caller]
pub fn write_selector_config(p: &Project, endpoint: &str, key_variable: &str, timeout_ms: u64) {
    let dir = p.config_root();
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    let path = dir.join("selector.yaml");
    fs::write(
        &path,
        format!(
            "protocol: {}\nendpoint: {endpoint}\nmodel: {}\nkey_variable: {key_variable}\ntimeout_ms: {timeout_ms}\n",
            shipped("protocol"),
            shipped("model")
        ),
    )
    .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}

/// The capability log's decision lines (05.48) as `(session, capability id, values, selected)`.
pub fn decisions(log: &str) -> Vec<Decision> {
    log.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                [_, session, "decision", id, values, outcome] => Some(Decision {
                    session: (*session).to_string(),
                    capability: (*id).to_string(),
                    values: values.split(',').map(str::to_string).collect(),
                    selected: *outcome == "selected",
                }),
                _ => None,
            }
        })
        .collect()
}

/// One decision line of the capability log.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// The session id.
    pub session: String,
    /// The capability id.
    pub capability: String,
    /// One value per statement, in order (`-` for one the answer left out).
    pub values: Vec<String>,
    /// `selected` (true) or `not-selected`.
    pub selected: bool,
}

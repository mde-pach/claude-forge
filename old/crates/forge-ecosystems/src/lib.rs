//! The built-in packs' ecosystem code (§5.3): what reads an ecosystem's manifest entries
//! (`forms`) and its lock files (`locks`), the formats that need real parsing (PEP 508, Poetry
//! constraints, npm ranges, uv's and pnpm's locks …), and what readies a copy of the project
//! with an environment of it linked (`prepare`, §10.6: Python's `PYTHONPATH`), and what asks a
//! language's types server (`types`, §15: the questions behind forge-engine's generic daemon)
//! and what tells the modules a distribution provides (`modules`, §10.4).
//!
//! Each piece is declared by the ecosystem that owns it, in its pack's `ecosystem.yaml`
//! (`ecosystems.<id>.code: {forms, locks, prepare}`), and is a function of the module named after
//! that pack (`packs/python` → [`python`]). The registry is built from the declarations at build
//! time ([`forge_packs::for_each_form`], [`forge_packs::for_each_lock_reader`],
//! [`forge_packs::for_each_prepare`]): a declaration without its function does not compile, and a
//! function no ecosystem declares is never called. Detection (forge-detect's `deps` and `locks`)
//! and the checker's base tree call them by the names the data gives; which files, which keys,
//! and how names compare are the data's, not this code's.
//!
//! The same holds of a sandbox value (§7.2, `{docker-socket}`): a value of this machine a
//! `sandbox` target names, which the render layer, below the extensions' crate, resolves when it
//! plans the settings. Its data is the builtin data `sandbox_values` (`<name>: {code, missing,
//! …}`), its code a function of [`values`]' table, by the data's `code` ([`docker`]).
//!
//! This is not the extension contract (§6.4) on purpose: detection and the hooks run it on their
//! hot paths, before any pack is loaded, and the extensions' crate sits above the checker that
//! detection serves. The code here depends only on the packs' crate, and costs a table lookup.

pub mod docker;
pub mod python;
pub mod typescript;

use std::ffi::OsString;
use std::path::Path;

use serde_json::Value;

/// What a form read of one manifest entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// The dependencies, in order: the name as written, the lowest version its specifier admits
    /// (`""`: unknown). Detection normalises the names as the ecosystem says (`names`).
    pub deps: Vec<(String, String)>,
    /// The package manager the entry pins.
    pub pin: Option<Pin>,
}

/// A pinned package manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    /// The version as written (`9.1.0` of `pnpm@9.1.0+sha…`).
    pub written: String,
    /// As a dependency's version: the lowest one it admits.
    pub version: String,
}

/// A form's code: an entry's value (`star`: read at a `*` key, so a list of what the form reads).
pub type FormFn = fn(&Value, bool) -> Read;

/// A lock reader's code: a lock file's text → the packages it resolves at top level, name as
/// written → version, in order (the first of a name wins). A lock that does not parse resolves
/// nothing.
pub type LockFn = fn(&str) -> Vec<(String, String)>;

/// A prepare's code: the repository (`root`), the environments of its ecosystem a copy of it
/// (`dest`) links (paths relative to both), → the variables a run in the copy sets; Err: why the
/// copy cannot be made isolated.
pub type PrepareFn = fn(&Path, &[String], &Path) -> Result<Vec<(String, OsString)>, String>;

macro_rules! forms {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const FORMS: &[(&str, FormFn)] = &[ $( ($name, crate::$($seg)::+::$f as FormFn) ),* ];
    };
}

macro_rules! lock_readers {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const LOCKS: &[(&str, LockFn)] = &[ $( ($name, crate::$($seg)::+::$f as LockFn) ),* ];
    };
}

macro_rules! prepares {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const PREPARES: &[(&str, PrepareFn)] = &[ $( ($name, crate::$($seg)::+::$f as PrepareFn) ),* ];
    };
}

macro_rules! types_codes {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const TYPES: &[(&str, fn() -> forge_engine::types::Code)] =
            &[ $( ($name, crate::$($seg)::+::types::$f) ),* ];
    };
}

macro_rules! names_codes {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const NAMES: &[(&str, fn() -> Names)] = &[ $( ($name, crate::$($seg)::+::$f) ),* ];
    };
}

macro_rules! modules_codes {
    ($( ($name:literal, $f:ident, $($seg:ident)::+) ),* $(,)?) => {
        const MODULES: &[(&str, fn() -> Modules)] = &[ $( ($name, crate::$($seg)::+::$f) ),* ];
    };
}

forge_packs::for_each_form!(forms);
forge_packs::for_each_modules!(modules_codes);
forge_packs::for_each_names!(names_codes);
forge_packs::for_each_types_code!(types_codes);
forge_packs::for_each_lock_reader!(lock_readers);
forge_packs::for_each_prepare!(prepares);

/// The form called `name` (`requirements`, `ranges` …).
pub fn form(name: &str) -> Option<FormFn> {
    FORMS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// The lock reader called `name` (`toml-packages`, `pnpm-lock` …).
pub fn lock_reader(name: &str) -> Option<LockFn> {
    LOCKS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// The prepare called `name` (`python-paths`).
pub fn prepare(name: &str) -> Option<PrepareFn> {
    PREPARES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// A `modules` code (§10.4): the modules each installed distribution provides, from the
/// environment's package directories, and those a distribution provides by its name alone.
#[derive(Debug, Clone, Copy)]
pub struct Modules {
    pub installed: fn(
        &[std::path::PathBuf],
    )
        -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    pub guess: fn(&str) -> Vec<String>,
}

/// A `names` code (§5.3): how an ecosystem's package names compare.
#[derive(Debug, Clone, Copy)]
pub struct Names {
    /// The name as it compares.
    pub norm: fn(&str) -> String,
    /// The prefix a wildcard name (`@scope/*`) stands for, where names have scopes.
    pub wildcard: fn(&str) -> Option<&str>,
    /// Packages are installed under their scope's directory (`node_modules/@scope/name`).
    pub scoped: bool,
}

impl Names {
    /// Names compare as written.
    pub const EXACT: Names = Names {
        norm: str::to_string,
        wildcard: |_| None,
        scoped: false,
    };

    /// The name as it compares.
    pub fn normalise(&self, name: &str) -> String {
        (self.norm)(name)
    }

    /// The prefix a wildcard name (`@scope/*`) stands for.
    pub fn scope<'a>(&self, name: &'a str) -> Option<&'a str> {
        (self.wildcard)(name)
    }
}

impl Default for Names {
    fn default() -> Self {
        Names::EXACT
    }
}

/// The names code called `code` (an ecosystem's `names`); none, or an unknown one: as written.
pub fn names(code: Option<&str>) -> Names {
    code.and_then(|c| NAMES.iter().find(|(n, _)| *n == c))
        .map_or(Names::EXACT, |(_, f)| f())
}

/// How the built-in ecosystem `eco`'s package names compare.
pub fn names_of(eco: &str) -> Names {
    names(forge_packs::ecosystem::builtin().names(eco))
}

/// The modules code called `name` (`python-modules`).
pub fn modules(name: &str) -> Option<Modules> {
    MODULES.iter().find(|(n, _)| *n == name).map(|(_, f)| f())
}

/// The types code called `name` (`ty`, `typescript`: an adapter's `types_engine.code`, §15):
/// what the engine's daemon starts its server with and asks it through, and what the checker
/// configures it with.
pub fn types_code(name: &str) -> Option<forge_engine::types::Code> {
    TYPES.iter().find(|(n, _)| *n == name).map(|(_, f)| f())
}

/// A sandbox value's code: its data entry, the environment → the paths it stands for; `None`:
/// this machine has none (the data's `missing` says why).
pub type ValueFn = fn(&Value, Env<'_>) -> Option<Vec<std::path::PathBuf>>;

/// The environment a sandbox value's code reads, by variable name (tests give their own).
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// This process's environment, an empty variable as unset.
pub fn env_var(var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|v| !v.is_empty())
}

/// The sandbox values' code, by the name the data's `code` gives.
const VALUES: &[(&str, ValueFn)] = &[("docker-socket", docker::docker_socket as ValueFn)];

/// The sandbox value code called `name` (`docker-socket`).
pub fn value(name: &str) -> Option<ValueFn> {
    VALUES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// What the builtin data `sandbox_values` gives of each value.
pub mod values {
    /// The builtin data of the sandbox values.
    pub const DATA: &str = "sandbox_values";
}

#[cfg(test)]
mod tests {
    /// Each sandbox value of the built-in packs' data names code of [`super::VALUES`], and each
    /// such code is named.
    #[test]
    fn every_sandbox_value_has_its_code() {
        let data = forge_packs::builtin_data::builtin(super::values::DATA).unwrap();
        let named: Vec<&str> = data
            .values()
            .map(|v| v["code"].as_str().expect("code"))
            .collect();
        for n in &named {
            assert!(super::value(n).is_some(), "sandbox value code {n}");
        }
        for (n, _) in super::VALUES {
            assert!(named.contains(n), "{n} is no sandbox value's code");
        }
    }

    /// Each built-in types engine's `code` is its ecosystem's declared types code.
    #[test]
    fn every_types_engine_names_its_code() {
        for l in forge_packs::language::builtin() {
            let Some(t) = &l.types else { continue };
            let (tool, section) = forge_packs::types_engine::builtin(t.engine)
                .unwrap_or_else(|| panic!("no adapter serves the {} types engine", t.engine));
            assert!(
                forge_packs::ecosystem::find_code("types", &section.code).is_some(),
                "{tool}: types_engine.code {} is no ecosystem's code.types",
                section.code
            );
        }
    }

    #[test]
    fn every_declaration_has_its_code() {
        for c in forge_packs::ecosystem::builtin_code() {
            let found = match c.kind {
                "forms" => super::form(c.name).is_some(),
                "locks" => super::lock_reader(c.name).is_some(),
                "types" => super::types_code(c.name).is_some(),
                "modules" => super::modules(c.name).is_some(),
                "names" => super::NAMES.iter().any(|(n, _)| *n == c.name),
                _ => super::prepare(c.name).is_some(),
            };
            assert!(found, "{} {}", c.kind, c.name);
        }
        assert_eq!(
            super::FORMS.len()
                + super::LOCKS.len()
                + super::PREPARES.len()
                + super::TYPES.len()
                + super::MODULES.len()
                + super::NAMES.len(),
            forge_packs::ecosystem::builtin_code().len()
        );
    }
}

//! The built-in packs' ecosystem code (§5.3): what reads an ecosystem's manifest entries
//! (`forms`) and its lock files (`locks`), the formats that need real parsing (PEP 508, Poetry
//! constraints, npm ranges, uv's and pnpm's locks …).
//!
//! Each piece is declared by the ecosystem that owns it, in its pack's `ecosystem.yaml`
//! (`ecosystems.<id>.code: {forms, locks}`), and is a function of the module named after that
//! pack (`packs/python` → [`python`]). The registry is built from the declarations at build
//! time ([`forge_packs::for_each_form`], [`forge_packs::for_each_lock_reader`]): a declaration
//! without its function does not compile, and a function no ecosystem declares is never called.
//! Detection ([`forge_detect`'s dependency and lock readers]) calls them by the names the data
//! gives; which files, which keys, and how names compare are the data's, not this code's.
//!
//! This is not the extension contract (§6.4) on purpose: detection and the hooks run it on their
//! hot paths, before any pack is loaded, and the extensions' crate sits above the checker that
//! detection serves. The code here depends only on the packs' crate, and costs a table lookup.

pub mod python;
pub mod typescript;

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

forge_packs::for_each_form!(forms);
forge_packs::for_each_lock_reader!(lock_readers);

/// The form called `name` (`requirements`, `ranges` …).
pub fn form(name: &str) -> Option<FormFn> {
    FORMS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// The lock reader called `name` (`toml-packages`, `pnpm-lock` …).
pub fn lock_reader(name: &str) -> Option<LockFn> {
    LOCKS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_declaration_has_its_code() {
        for c in forge_packs::ecosystem::builtin_code() {
            let found = match c.kind {
                "forms" => super::form(c.name).is_some(),
                "locks" => super::lock_reader(c.name).is_some(),
                _ => true,
            };
            assert!(found, "{} {}", c.kind, c.name);
        }
        assert_eq!(
            super::FORMS.len() + super::LOCKS.len(),
            forge_packs::ecosystem::builtin_code()
                .iter()
                .filter(|c| matches!(c.kind, "forms" | "locks"))
                .count()
        );
    }
}

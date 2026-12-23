//! Spec chapter 03: conditions and project facts (spec/03-conditions-and-facts.md).
//!
//! One test per behaviour, named `s03_<M>_<slug>` after behaviour 03.M: conditions (`conditions`), repository files
//! and units (`files_units`), dependencies, facts and libraries (`facts`), languages and file roles (`roles`),
//! `ecosystem.yaml`, the engine data and regular expressions (`ecosystem_data`).

// Not observable: 03.42 (a language's `types` is one map: two type tools cannot be written), 03.48 (computing roles
// once per command is how, not what: every site seeing the same patterns is 03.43's and 03.18's tests).
// Elsewhere: 03.71 (an environment activated in the agent's shell) in 09.114's and 09.115's tests.

mod conditions;
mod ecosystem_data;
mod environments;
mod facts;
mod files_units;
mod fixtures;
mod managers;
mod roles;

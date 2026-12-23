//! Spec chapter 02: packs (spec/02-packs.md).
//!
//! One test per behaviour, named `s02_<M>_<slug>` after behaviour 02.M: sources, identity, nesting, levels
//! (`activation`), replacement, overrides, placement, layout, data and code binding (`items`), validation,
//! `forge pack validate` and `forge pack test` (`validation`).

// Not observable: 02.32 (constrains the bundled packs only; a test cannot add a bundled pack), 02.40, 02.41, 02.45,
// 02.47 (code entries exist only in bundled packs, 02.42; their soundness is 02.57).
// Elsewhere: 02.17 (no pack at user level) in 10.69's and 10.70's tests, the refusals of pack files alone in
// `crates/forge-packs/tests/refusals.rs`, 02.50 (the schemas) in that crate's `schemas.rs`.

mod activation;
mod items;
mod validation;

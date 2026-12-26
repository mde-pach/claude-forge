//! Layer 3 of Forge, pack code: the bundled packs' ecosystem code, written against forge-sdk only.
//!
//! One module per pack that binds the code in its `pack.yaml` `code:` list, each registering its own functions:
//!
//! - [`python`] (`packs/python`): form `python-classifiers`; type service `ty`; and `python`, the ecosystem
//!   `pypi`'s own code: names, versions, modules, probe, prepare.
//! - [`typescript`] (`packs/typescript`): form `pnpm-lock`; type services `typescript` (the native compiler's
//!   language server) and `tsserver`.
//! - [`docker`] (`packs/docker`): sandbox value `docker-socket`.
//!
//! Which files, which keys, which order, and which ecosystem uses which code are the packs' data; this code only
//! reads what their words cannot say.

#![warn(missing_docs)]

pub mod docker;
mod lsp;
pub mod python;
mod type_server;
pub mod typescript;

use forge_sdk::Registry;

/// Registers every function of this crate.
pub fn register(registry: &mut Registry) {
    python::register(registry);
    typescript::register(registry);
    docker::register(registry);
}

//! Layer 3 of Forge, pack code: the bundled packs' ecosystem code, written against forge-sdk only.
//!
//! One module per pack that binds the code in its `pack.yaml` `code:` list, each registering its own functions:
//!
//! - [`python`] (`packs/python`): forms `requirements`, `requirements-file`, `constraints`; lock readers
//!   `toml-packages`, `pipfile-lock`; type service `ty`; and `python`, the ecosystem `pypi`'s own code: names,
//!   modules, probe, prepare, write-deps.
//! - [`typescript`] (`packs/typescript`): forms `ranges`, `pin`; lock readers `npm-lock`, `pnpm-lock`, `yarn-lock`,
//!   `bun-lock`; type services `typescript` (the native compiler's language server) and `tsserver`; and `npm`, the
//!   ecosystem `npm`'s own code: write-deps.
//! - [`docker`] (`packs/docker`): sandbox value `docker-socket`.
//!
//! Which files, which keys, which order, and which ecosystem uses which code are the packs' data; this code only
//! reads the formats.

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

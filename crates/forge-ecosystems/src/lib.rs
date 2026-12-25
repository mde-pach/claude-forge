//! Layer 3 of Forge, pack code: the bundled packs' ecosystem code, written against forge-sdk only.
//!
//! One module per pack that binds the code in its `pack.yaml` `code:` list, each registering its own functions:
//!
//! - [`python`] (`packs/python`): forms `requirements`, `requirements-file`, `constraints`; lock readers
//!   `toml-packages`, `pipfile-lock`; names `pep503`; modules `python-modules`; prepare `python-paths`;
//!   type service `ty`; write-deps `pyproject-deps`.
//! - [`typescript`] (`packs/typescript`): forms `ranges`, `pin`; lock readers `npm-lock`, `pnpm-lock`, `yarn-lock`,
//!   `bun-lock`; names `scoped`; type services `typescript` (the native compiler's language server) and `tsserver`;
//!   write-deps `package-json-deps`.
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

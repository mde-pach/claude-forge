//! Layer 3 of Forge, pack code: the bundled packs' extensions, written against forge-sdk only.
//!
//! Every `check` and `setup-action` a bundled pack's `code:` list binds has its module here, named after the code
//! entry, under the module of its pack; each module registers its own function (and the schema of each data name it
//! reads) in its `register`:
//!
//! | Pack | Code |
//! |---|---|
//! | [`docker`] | check `docker-nonroot`; [`docker::compose`]: check `testcontainers-advice`, setup action `compose-services` |
//! | [`docs`] | check `docs-mentions` |
//! | [`kubernetes`] | check `kube-manifests`; [`kubernetes::helm`]: check `helm` |
//! | [`openapi`] | check `openapi-specs` |
//! | [`python`] | checks `condor`, `env-example-py`, `import-linter`, `public-api-py`, `pinned-requirements`, `drf-permissions`, `alembic-fk-index`, `squawk-alembic`; setup action `settings` |
//! | [`supply_chain`] | check `new-deps` |
//! | [`terraform`] | check `tflint` |
//! | [`typescript`] | checks `env-example-ts`, `snapshot-stale`, `public-api-ts`, `prisma-drops`; setup action `test-runners` |
//!
//! An extension gets one request and answers one response (spec 08.56): it reads only what its code entry
//! declared, runs its tools only through the request's resolved command lines and the process port, and never
//! fails a run by its own failure (08.60). [`support`] holds what several share.

#![warn(missing_docs)]

pub mod docker;
pub mod docs;
pub mod kubernetes;
pub mod openapi;
pub mod python;
pub mod supply_chain;
pub mod terraform;
pub mod typescript;

mod support;

use forge_sdk::Registry;

/// Registers every extension of this crate.
pub fn register(registry: &mut Registry) {
    docker::register(registry);
    docs::register(registry);
    kubernetes::register(registry);
    openapi::register(registry);
    python::register(registry);
    supply_chain::register(registry);
    terraform::register(registry);
    typescript::register(registry);
}

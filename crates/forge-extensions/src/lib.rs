//! Layer 3 of Forge, pack code: the bundled packs' extensions, written against forge-sdk only.
//!
//! Every `check` and `setup-action` a bundled pack's `code:` list binds has its module here, named after the code
//! entry, under the directory of its pack. [`register`] is their one table: each line names a code entry, its
//! function and the schema of each data name it reads.
//!
//! An extension gets one request and answers one response (spec 08.56): it reads only what its code entry
//! declared, runs its tools only through the request's resolved command lines and the process port, and never
//! fails a run by its own failure (08.60). `support` holds what several share.

#![warn(missing_docs)]

mod docker {
    pub(crate) mod nonroot;
    pub(crate) mod compose {
        pub(crate) mod advice;
        pub(crate) mod services;
        pub(crate) mod setup;
    }
}
mod docs {
    pub(crate) mod mentions;
}
mod kubernetes {
    pub(crate) mod manifests;
    pub(crate) mod helm {
        pub(crate) mod lint;
    }
}
mod openapi {
    pub(crate) mod specs;
}
mod python {
    pub(crate) mod alembic;
    pub(crate) mod condor;
    pub(crate) mod drf_permissions;
    pub(crate) mod env_example;
    pub(crate) mod import_linter;
    pub(crate) mod pinned_requirements;
    pub(crate) mod public_api;
    pub(crate) mod pytest_settings;
    mod whole;
}
mod supply_chain {
    pub(crate) mod new_deps;
}
mod terraform {
    pub(crate) mod tflint;
}
mod typescript {
    pub(crate) mod env_example;
    pub(crate) mod prisma_drops;
    pub(crate) mod public_api;
    pub(crate) mod snapshot_stale;
    pub(crate) mod test_runners;
}

mod support;

use forge_sdk::{Registry, kind};

use docker::compose::{advice, services, setup};
use kubernetes::helm::lint;
use python::alembic::{fk_index, squawk};
use support::{propose, respond};

/// A check's function as the registry takes it: the request and ports in, the response out.
macro_rules! check {
    ($code:path) => {
        |req, ports| respond(req, ports, $code)
    };
}

/// Registers every extension of this crate: one line each, by pack.
pub fn register(r: &mut Registry) {
    r.add::<kind::Check>("docker-nonroot", check!(docker::nonroot::check))
        .data::<docker::nonroot::DockerData>(docker::nonroot::DATA)
        .data::<docker::nonroot::SyntaxData>(docker::nonroot::SYNTAX);
    r.add::<kind::Check>("testcontainers-advice", check!(advice::check)).data::<services::Data>(services::DATA);
    r.add::<kind::SetupAction>("compose-services", |req, _| propose(req, setup::code))
        .data::<services::Data>(services::DATA);
    r.add::<kind::Check>("docs-mentions", check!(docs::mentions::check))
        .data::<docs::mentions::Data>(docs::mentions::DATA);
    r.add::<kind::Check>("kube-manifests", check!(kubernetes::manifests::check))
        .data::<kubernetes::manifests::Data>(kubernetes::manifests::DATA);
    r.add::<kind::Check>("helm", check!(lint::check));
    r.add::<kind::Check>("openapi-specs", check!(openapi::specs::check));
    r.add::<kind::Check>("condor", check!(python::condor::check))
        .data::<python::condor::CondorData>(python::condor::DATA);
    r.add::<kind::Check>("env-example-py", check!(python::env_example::check));
    r.add::<kind::Check>("import-linter", check!(python::import_linter::check));
    r.add::<kind::Check>("public-api-py", check!(python::public_api::check));
    r.add::<kind::Check>("pinned-requirements", check!(python::pinned_requirements::check));
    r.add::<kind::Check>("drf-permissions", check!(python::drf_permissions::check));
    r.add::<kind::Check>("alembic-fk-index", check!(fk_index::check));
    r.add::<kind::Check>("squawk-alembic", check!(squawk::check)).data::<squawk::SquawkData>(squawk::DATA);
    r.add::<kind::SetupAction>("settings", |req, _| propose(req, python::pytest_settings::code));
    r.add::<kind::Check>("new-deps", check!(supply_chain::new_deps::check))
        .data::<supply_chain::new_deps::Data>(supply_chain::new_deps::DATA);
    r.add::<kind::Check>("tflint", check!(terraform::tflint::check))
        .data::<terraform::tflint::TflintData>(terraform::tflint::DATA);
    r.add::<kind::Check>("env-example-ts", check!(typescript::env_example::check));
    r.add::<kind::Check>("snapshot-stale", check!(typescript::snapshot_stale::check));
    r.add::<kind::Check>("public-api-ts", check!(typescript::public_api::check));
    r.add::<kind::Check>("prisma-drops", check!(typescript::prisma_drops::check));
    r.add::<kind::SetupAction>("test-runners", |req, _| propose(req, typescript::test_runners::code));
}

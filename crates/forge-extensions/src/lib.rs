//! Layer 3 of Forge, pack code: the bundled packs' extensions, written against forge-sdk only.
//!
//! Every `check` and `setup-action` a bundled pack's `code:` list binds has its module here, named after the code
//! entry, under the directory of its pack. [`register`] is their one table: each line names a code entry, its
//! function and the schema of each data name it reads.
//!
//! An extension gets one request and answers one response (spec 08.56): it reads only what its code entry
//! declared, runs its tools only through the port of declared tools, and never fails a run by its own failure (08.60). `support` holds what several share.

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
    pub(crate) mod breaking;
    pub(crate) mod lint;
    mod specs;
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
}
mod supply_chain {
    pub(crate) mod new_deps;
}
mod terraform {
    pub(crate) mod tflint;
}
mod typescript {
    pub(crate) mod dependency_cruiser;
    pub(crate) mod env_example;
    pub(crate) mod prisma_drops;
    pub(crate) mod public_api;
    pub(crate) mod snapshot_stale;
    pub(crate) mod test_runners;
}

mod support;

use forge_sdk::{Registry, kind};

use docker::compose::{advice, services, setup};
use forge_sdk::action::CheckFn;
use kubernetes::helm::lint;
use python::alembic::{fk_index, squawk};
use support::{propose, respond, respond_to_change};

/// A check's function as the registry takes it: the request and ports in, the response out.
macro_rules! check {
    ($code:path) => {
        CheckFn::Tree(|req, ports| respond(req, ports, $code))
    };
}

/// The function of a check that judges what the change does: the change in too (08.28).
macro_rules! check_change {
    ($code:path) => {
        CheckFn::Change(|req, change, ports| respond_to_change(req, change, ports, $code))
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
    r.add::<kind::Check>("docs-mentions", check_change!(docs::mentions::check))
        .data::<docs::mentions::Data>(docs::mentions::DATA);
    r.add::<kind::Check>("kube-manifests", check!(kubernetes::manifests::check))
        .data::<kubernetes::manifests::Data>(kubernetes::manifests::DATA);
    r.add::<kind::Check>("helm", check!(lint::check));
    r.add::<kind::Check>("openapi-lint", check!(openapi::lint::check));
    r.add::<kind::Check>("openapi-breaking", check_change!(openapi::breaking::check));
    r.add::<kind::Check>("condor", check!(python::condor::check))
        .data::<python::condor::CondorData>(python::condor::DATA);
    r.add::<kind::Check>("env-example-py", check_change!(python::env_example::check));
    r.add::<kind::Check>("import-linter", check!(python::import_linter::check));
    r.add::<kind::Check>("public-api-py", check_change!(python::public_api::check));
    r.add::<kind::Check>("pinned-requirements", check_change!(python::pinned_requirements::check));
    r.add::<kind::Check>("drf-permissions", check!(python::drf_permissions::check));
    r.add::<kind::Check>("alembic-fk-index", check!(fk_index::check));
    r.add::<kind::Check>("squawk-alembic", check!(squawk::check)).data::<squawk::SquawkData>(squawk::DATA);
    r.add::<kind::SetupAction>("settings", |req, _| propose(req, python::pytest_settings::code));
    r.add::<kind::Check>("new-deps", check_change!(supply_chain::new_deps::check))
        .data::<supply_chain::new_deps::Data>(supply_chain::new_deps::DATA);
    r.add::<kind::Check>("tflint", check!(terraform::tflint::check))
        .data::<terraform::tflint::TflintData>(terraform::tflint::DATA);
    r.add::<kind::Check>("dependency-cruiser", check!(typescript::dependency_cruiser::check));
    r.add::<kind::Check>("env-example-ts", check_change!(typescript::env_example::check));
    r.add::<kind::Check>("snapshot-stale", check_change!(typescript::snapshot_stale::check));
    r.add::<kind::Check>("public-api-ts", check_change!(typescript::public_api::check));
    r.add::<kind::Check>("prisma-drops", check!(typescript::prisma_drops::check));
    r.add::<kind::SetupAction>("test-runners", |req, _| propose(req, typescript::test_runners::code));
}

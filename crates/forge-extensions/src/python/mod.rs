//! The extensions of the `python` pack.

use forge_core::Report;

use crate::Ext;

mod condor;
pub mod django;
mod env_fields;
pub mod import_linter;
pub mod library;
pub mod pip;
pub mod pytest;
pub mod sqlalchemy;
mod stubs;

pub use condor::{Hit, counted_hits, in_class_body, parse_json, unparsed};

/// `forge_condor`: the Python code a change leaves unused (Forge's pinned condor).
pub fn condor(x: &Ext<'_>, args: &[String]) -> Report {
    condor::condor(&x.run(), args)
}

/// `forge_stub_sync`: new public names of a module appear in its `.pyi`.
pub fn stub_sync(x: &Ext<'_>, args: &[String]) -> Report {
    stubs::stub_sync(&x.run(), args)
}

/// `forge_env_example_py`: a pydantic-settings class's fields are in the `.env` template.
pub fn env_example_py(x: &Ext<'_>, _args: &[String]) -> Report {
    crate::support::env::env_example(&x.run(), &env_fields::SETTINGS)
}

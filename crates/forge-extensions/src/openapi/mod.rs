//! The extensions of the `openapi` pack.

use forge_core::Report;

use crate::Ext;

mod specs;

/// `forge_openapi_specs`: the OpenAPI documents, read from their content.
pub fn openapi_specs(x: &Ext<'_>, args: &[String]) -> Report {
    specs::openapi_specs(&x.cx(), args)
}

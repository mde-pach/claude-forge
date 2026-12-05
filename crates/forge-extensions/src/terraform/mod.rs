//! The `terraform` pack's extensions.

mod tflint;

use forge_sdk::Registry;

/// Registers the `terraform` pack's extensions.
pub fn register(r: &mut Registry) {
    tflint::register(r);
}

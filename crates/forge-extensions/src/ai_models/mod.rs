//! The extensions of the `ai-models` pack.

use forge_check::builtins::CheckBuiltin;
use forge_core::Report;

use crate::Ext;

pub mod model_ids;

/// `forge_model_ids`: deprecated and unknown Claude model ids on the change's lines.
pub fn model_ids(x: &Ext<'_>, args: &[String]) -> Report {
    model_ids::ModelIds.run(x.ctx, x.check, args)
}

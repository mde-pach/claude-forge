//! `forge internal <function>` (hidden, 04): an engine function or a pack extension for an enforcement, called by
//! name over the packs of the repository the command runs in (the bundled ones outside a repository), the action
//! request's JSON in and the response's JSON out (08.56).

use forge_check::{ApprovedTests, Engine, EngineFunctions};
use forge_project::Project;
use forge_sdk::Ports;
use forge_sdk::action::ActionRequest;
use forge_sdk::tools::NoTools;

use crate::context::Context;
use crate::exit::AppError;

/// The response of `function` (an engine function or a pack check, 04.72) to `request`, as JSON.
pub fn function(ctx: &Context<'_>, function: &str, request: &[u8]) -> Result<Vec<u8>, AppError> {
    let request: ActionRequest =
        serde_json::from_slice(request).map_err(|e| AppError::Other(format!("unreadable request: {e}")))?;
    let project = Project::pack_tool(ctx.world, ctx.inventory(), false, crate::project::HOT_PATH)?;
    let approved = ApprovedTests::new();
    let ports = Ports::of(ctx.world, &NoTools);
    let response = Engine::new(project.catalog()?, ctx.registry, &approved).call(function, &request, &ports);
    serde_json::to_vec(&response).map_err(|e| AppError::Other(e.to_string()))
}

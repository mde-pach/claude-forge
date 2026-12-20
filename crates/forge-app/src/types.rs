//! `forge types <op>` (hidden, 06 Formats "Type service requests"): one question to the unit's running type
//! service, JSON in and out. It never starts a service.

use forge_services::policy::WAITS;
use forge_services::types::client::{label, question};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{PROJECT, repository};

/// Asks the type service of `unit` (repository-relative, `""` for the root) the request `op` with the fields of
/// `fields` (a JSON object, or nothing); prints the answer as JSON. Exit 2 when no service answers.
pub fn types(ctx: &Context<'_>, unit: &str, op: &str, fields: Option<&[u8]>) -> Result<Exit, AppError> {
    let project = crate::project::project(ctx, PROJECT, crate::project::HOT_PATH)?;
    repository(&project)?;
    let client = (project.runtime(ctx.exe).types_client(unit, WAITS))
        .ok_or_else(|| AppError::Other(format!("{} has no socket", label())))?;
    let answer = question(&client, op, fields).map_err(|e| AppError::Other(e.to_string()))?;
    ctx.out.print(&format!("{answer}\n"))?;
    Ok(Exit::Done)
}

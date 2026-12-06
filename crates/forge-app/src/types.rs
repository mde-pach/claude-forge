//! `forge types <op>` (hidden, 06 Formats "Type service requests"): one question to the unit's running type
//! service, JSON in and out. It never starts a service.

use forge_services::policy::WAITS;
use forge_services::server::{Place, ServerName};
use forge_services::types::client::{TypesClient, label, question};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::repository;

/// Asks the type service of `unit` (repository-relative, `""` for the root) the request `op` with the fields of
/// `fields` (a JSON object, or nothing); prints the answer as JSON. Exit 2 when no service answers.
pub fn types(
    ctx: &Context<'_>,
    unit: &str,
    op: &str,
    fields: Option<&[u8]>,
) -> Result<Exit, AppError> {
    let world = ctx.world;
    let root = repository(world)?;
    let name = ServerName::Types {
        unit: unit.to_owned(),
    };
    let place = Place::of(&world.home, &root, &name, &world.env.tmpdir())
        .map_err(|e| AppError::Other(e.to_string()))?;
    let socket = place
        .socket
        .ok_or_else(|| AppError::Other(format!("{} has no socket", label(unit))))?;
    let client = TypesClient::new(&socket, WAITS);
    let answer = question(&client, op, fields).map_err(|e| AppError::Other(e.to_string()))?;
    ctx.out.print(&format!("{answer}\n"))?;
    Ok(Exit::Done)
}

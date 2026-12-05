//! `forge serve <server>` (hidden, 06): the words after `serve` parsed by forge-services, which runs the server
//! with what [`Prepared`] gives it.

use forge_app::Context;
use forge_core::ids::PathComponent;
use forge_services::hub::HubConfig;
use forge_services::mcp::McpConfig;
use forge_services::types::config::TypesConfig;
use forge_services::{Prepare, ServeTarget, ServeWorld, ServiceError};

/// Runs the server the words name until it ends: exit 0, or 2 with the error.
pub(crate) fn run(ctx: &Context<'_>, words: &[String]) -> u8 {
    let target = match ServeTarget::parse(words) {
        Ok(t) => t,
        Err(e) => {
            ctx.out.tell(&e.to_string());
            return 2;
        }
    };
    let root = match forge_app::project::repository(ctx.world) {
        Ok(r) => r,
        Err(e) => {
            ctx.out.tell(&e.to_string());
            return 2;
        }
    };
    let notes = |n| ctx.out.note(&n);
    let tools = forge_sdk::tools::NoTools;
    let sw = ServeWorld { world: ctx.world, tools: &tools, forge: ctx.exe, root: &root, notes: &notes };
    let mut prepared = Prepared;
    match forge_services::serve(&target, &mut prepared, sw) {
        Ok(()) => 0,
        Err(e) => {
            ctx.out.tell(&e.to_string());
            2
        }
    }
}

/// What each server runs with.
struct Prepared;

impl Prepare for Prepared {
    fn types(&mut self, unit: &str) -> Result<TypesConfig, ServiceError> {
        Err(ServiceError::Unknown(format!("the type service of {unit:?}")))
    }

    fn hub(&mut self, language: &PathComponent) -> Result<HubConfig, ServiceError> {
        Err(ServiceError::Unknown(language.to_string()))
    }

    fn mcp(&mut self, server: &PathComponent) -> Result<McpConfig, ServiceError> {
        Err(ServiceError::Unknown(server.to_string()))
    }
}

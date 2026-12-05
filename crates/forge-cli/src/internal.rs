//! `forge internal <function>` (hidden, 04): an engine function or a pack extension for an enforcement, the action
//! request's JSON on stdin and the response's JSON on stdout (08.56); and `internal download-forge <version>`, the
//! version launcher's detached download (12.33).

use std::collections::BTreeSet;
use std::io::Write;

use forge_app::Context;
use forge_check::{ApprovedTests, Engine, EngineFunctions};
use forge_packs::model::code::kind;
use forge_packs::{Catalog, Inputs};
use forge_sdk::Ports;
use forge_sdk::action::ActionRequest;
use forge_sdk::tools::NoTools;

use crate::cli::InternalArgs;
use crate::code::RegistryCode;
use crate::stdin_request;

/// Runs one internal entry; exit 0 with its answer, 2 when it could not answer.
pub(crate) fn run(ctx: &Context<'_>, args: &InternalArgs) -> u8 {
    if [args.function.as_str()] == forge_launcher::BACKGROUND_DOWNLOAD[1..] {
        // Detached, with stdio on /dev/null: whatever happens is seen in the cache, not here.
        return match args.args.as_slice() {
            [version] => u8::from(forge_launcher::background_download(ctx.world, version).is_err()),
            _ => 2,
        };
    }
    let request = stdin_request().unwrap_or_default();
    let ports = Ports::of(ctx.world, &NoTools);
    let answer = if ctx.registry.named::<kind::Check>(&args.function).is_ok() {
        ctx.registry.call_check(&args.function, &request, &ports).map_err(|e| e.to_string())
    } else {
        engine_function(ctx, &args.function, &request, &ports)
    };
    match answer {
        Ok(bytes) => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&bytes).and_then(|()| out.write_all(b"\n"));
            0
        }
        Err(e) => {
            ctx.out.tell(&e);
            2
        }
    }
}

/// An engine function (04.72) over the packs of the repository the command runs in (the bundled ones elsewhere).
fn engine_function(ctx: &Context<'_>, function: &str, request: &[u8], ports: &Ports<'_>) -> Result<Vec<u8>, String> {
    let request: ActionRequest = serde_json::from_slice(request).map_err(|e| format!("unreadable request: {e}"))?;
    let inputs = match forge_app::project::repository(ctx.world) {
        Ok(root) => Inputs::with_project(&root).map_err(|e| e.to_string())?,
        Err(_) => Inputs::bundled_only(),
    };
    let catalog = Catalog::load(&inputs, &ctx.inventory())
        .map_err(|issues| issues.into_vec().iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))?;
    let code = RegistryCode { registry: ctx.registry };
    let active = BTreeSet::new();
    let approved = ApprovedTests::new();
    let response = Engine::new(&catalog, &code, &active, &approved).call(function, &request, ports);
    serde_json::to_vec(&response).map_err(|e| e.to_string())
}

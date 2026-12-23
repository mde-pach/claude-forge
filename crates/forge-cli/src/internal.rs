//! `forge internal <function>` (hidden, 04): an engine function or a pack extension for an enforcement, the action
//! request's JSON on stdin and the response's JSON on stdout (08.56); and `internal download-forge <version>`, the
//! version launcher's detached download (12.33).

use std::io::Write;

use forge_app::Context;
use forge_core::ids::ReleaseVersion;

use crate::cli::Internal;
use crate::stdin_request;

/// Runs one internal entry; exit 0 with its answer, 2 when it could not answer.
pub(crate) fn run(ctx: &Context<'_>, internal: &Internal) -> u8 {
    let function = match internal {
        // Detached, with stdio on /dev/null: whatever happens is seen in the cache, not here.
        Internal::DownloadForge { version } => {
            let fetched = ReleaseVersion::parse(version).map(|v| forge_launcher::background_download(ctx.world, &v));
            return u8::from(!matches!(fetched, Ok(Ok(_))));
        }
        Internal::Function(words) => match words.first() {
            Some(function) => function,
            None => return 2,
        },
    };
    match forge_app::internal::function(ctx, function, &stdin_request().unwrap_or_default()) {
        Ok(bytes) => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&bytes).and_then(|()| out.write_all(b"\n"));
            0
        }
        Err(e) => {
            ctx.out.tell(&e.to_string());
            2
        }
    }
}

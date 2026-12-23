//! `forge internal download-forge <version>` (hidden): the version launcher's detached download (12.33).

use forge_app::Context;
use forge_core::ids::ReleaseVersion;

use crate::cli::Internal;

/// Runs one internal entry; exit 1 when it failed.
pub(crate) fn run(ctx: &Context<'_>, internal: &Internal) -> u8 {
    match internal {
        // Detached, with stdio on /dev/null: whatever happens is seen in the cache, not here.
        Internal::DownloadForge { version } => {
            let fetched = ReleaseVersion::parse(version).map(|v| forge_launcher::background_download(ctx.world, &v));
            u8::from(!matches!(fetched, Ok(Ok(_))))
        }
    }
}

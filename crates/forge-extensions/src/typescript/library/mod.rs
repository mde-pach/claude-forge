//! The extensions of the `typescript/library` pack.

use forge_core::Report;

use crate::Ext;
use crate::support::accepting;

mod public_api;

/// `forge_public_api_ts`: names the package exports keep a deprecation before they go.
pub fn public_api_ts(x: &Ext<'_>, _args: &[String]) -> Report {
    let tests =
        forge_check::scope::GlobList::new(x.check.roles.patterns(crate::support::TEST_FILES));
    accepting::filter(x.ctx, public_api::public_api(x.ctx, &tests), &[])
}

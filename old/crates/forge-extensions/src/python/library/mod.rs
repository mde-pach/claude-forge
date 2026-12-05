//! The extensions of the `python/library` pack.

use forge_core::Report;

use crate::Ext;
use crate::support::accepting;

mod public_api;

/// `forge_public_api_py`: names that leave a module's `__all__` keep a deprecation shim.
pub fn public_api_py(x: &Ext<'_>, _args: &[String]) -> Report {
    let tests =
        forge_check::scope::GlobList::new(x.check.roles.patterns(crate::support::TEST_FILES));
    accepting::filter(x.ctx, public_api::public_api(x.ctx, &tests), &[])
}

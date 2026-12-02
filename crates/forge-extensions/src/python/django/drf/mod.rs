//! The extensions of the `python/django/drf` pack.

use forge_core::Report;
use forge_core::builtin::Builtin;

use crate::Ext;
use crate::support::accepting;

mod permissions;

/// `forge_drf_permissions [files]`: DRF views set permissions unless the settings Django runs
/// with are restrictive.
pub fn drf_permissions(x: &Ext<'_>, args: &[String]) -> Report {
    let r = permissions::DrfPermissions.run(x.ctx, args);
    accepting::filter(x.ctx, r, &[permissions::HINT])
}

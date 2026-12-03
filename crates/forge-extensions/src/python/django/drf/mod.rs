//! The extensions of the `python/django/drf` pack.

use forge_core::Report;
use forge_core::builtin::Builtin;

use forge_check::scope::GlobList;

use crate::Ext;
use crate::support::{TEST_FILES, accepting};

mod permissions;

/// `forge_drf_permissions [files]`: DRF views set permissions unless the settings Django runs
/// with are restrictive.
pub fn drf_permissions(x: &Ext<'_>, args: &[String]) -> Report {
    let drf = permissions::DrfPermissions {
        tests: GlobList::new(x.check.roles.patterns(TEST_FILES)),
    };
    let r = drf.run(x.ctx, args);
    accepting::filter(x.ctx, r, &[permissions::HINT])
}

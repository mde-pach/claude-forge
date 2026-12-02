//! The extensions of the `python/pip` pack.

use forge_core::Report;

use crate::Ext;

mod pinned;

/// `forge_pinned_requirements`: an added requirement pins `==` where the file does.
pub fn pinned_requirements(x: &Ext<'_>, args: &[String]) -> Report {
    pinned::pinned_requirements(&x.run(), args)
}

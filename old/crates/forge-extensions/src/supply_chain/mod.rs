//! The extensions of the `supply-chain` pack: the registries.

use forge_core::Report;
use forge_core::builtin::Builtin;

use crate::Ext;
use crate::support::accepting;

pub mod new_deps;

/// `forge_new_deps <pypi|npm> <cooldown seconds>`: new dependency names exist on their registry,
/// are not deprecated, and are not too new.
pub fn new_deps(x: &Ext<'_>, args: &[String]) -> Report {
    let r = new_deps::NewDeps::new(x.opts.registries.clone()).run(x.ctx, args);
    accepting::filter(x.ctx, r, &[])
}

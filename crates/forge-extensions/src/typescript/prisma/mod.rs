//! The extensions of the `typescript/prisma` pack.

use forge_core::Report;

use crate::Ext;

mod drops;

/// `forge_prisma_drops`: the columns and tables a migration drops.
pub fn prisma_drops(x: &Ext<'_>, args: &[String]) -> Report {
    drops::prisma_drops(&x.run(), args)
}

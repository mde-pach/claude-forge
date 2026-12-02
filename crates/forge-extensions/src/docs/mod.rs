//! The extensions of the `docs` pack.

use forge_core::Report;

use crate::Ext;

mod mentions;

/// `forge_docs_mentions`: doc lines naming identifiers the change removed.
pub fn docs_mentions(x: &Ext<'_>, args: &[String]) -> Report {
    mentions::docs_mentions(&x.run(), args)
}

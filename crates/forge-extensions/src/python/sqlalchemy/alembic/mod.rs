//! The extensions of the `python/sqlalchemy/alembic` pack: Alembic's revisions.

use forge_core::Report;

use crate::Ext;

mod migrations;

/// `forge_squawk_alembic`: Squawk on the SQL of the change's revisions.
pub fn squawk_alembic(x: &Ext<'_>, args: &[String]) -> Report {
    migrations::squawk_alembic(&x.run(), args)
}

/// `forge_alembic_fk_index`: a foreign key column of `upgrade()` gets a leading index.
pub fn alembic_fk_index(x: &Ext<'_>, args: &[String]) -> Report {
    migrations::alembic_fk_index(&x.run(), args)
}

/// `forge_models_registered`: a module mapping tables is imported where Alembic sees it.
pub fn models_registered(x: &Ext<'_>, args: &[String]) -> Report {
    migrations::models_registered(&x.run(), args)
}

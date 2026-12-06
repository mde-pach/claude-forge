//! Files a desktop leaves in directories, never part of a pack: shared by the build script's walk and the loader's.

/// Their names.
pub(crate) const DESKTOP_LITTER: &[&str] = &[".DS_Store"];

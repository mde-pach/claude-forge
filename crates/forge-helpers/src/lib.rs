//! Code the engine shares between its crates: the config-file readers and the key assertions
//! of the `keys` target (`keys`), the edits Forge makes to config files (`edits`, and the
//! test-runner setups of the offers, `test_setup`), the modules with no type information
//! (`untyped`), and small readers (`util`).
//!
//! The helpers that used to live here (`new_deps`, `public_api`, `drf_permissions`) are pack
//! extensions now (forge-extensions, §6.4).

pub mod edits;
pub mod keys;
pub mod test_setup;
pub mod untyped;
pub mod util;

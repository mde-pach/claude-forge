//! Code the engine shares between its crates: the config-file readers and the key assertions
//! of the `keys` target (`keys`), the edits Forge makes to config files (`edits`, and the
//! test-runner setups of the offers, `test_setup`), and small readers (`util`). (The modules
//! with no type information are the python pack's types code now, forge-ecosystems.)
//!
//! The helpers that used to live here (`new_deps`, `public_api`, `drf_permissions`) are pack
//! extensions now (forge-extensions, §6.4).

pub mod edits;
pub mod keys;
pub mod test_setup;
pub mod util;

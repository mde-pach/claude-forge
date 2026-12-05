//! Code the engine shares between its crates: the config-file readers and the key assertions
//! of the `keys` target (`keys`), the edits Forge makes to config files (`edits`: TOML keys, a
//! JSON key, lines, YAML items, INI sections' keys, an object's members), and small readers
//! (`util`). (The modules with no type information are the python pack's types code now,
//! forge-ecosystems.)
//!
//! The helpers that used to live here (`new_deps`, `public_api`, `drf_permissions`, the offers'
//! pytest settings and test runners' setups) are pack code now (forge-extensions, §6.4, §3.5).

pub mod edits;
pub mod keys;
pub mod util;

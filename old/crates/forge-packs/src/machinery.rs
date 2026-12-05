//! The engine's own builtins: the `forge_<name>` shell functions a check command reaches that
//! are machinery, generic over the packs' data (§6.4). Everything else a command calls is an
//! extension a built-in pack declares (`extensions:` in its `pack.yaml`, [`crate::extension`]).
//! Read by the build script too (an extension may not take one of these names).

/// The machinery's names, without `forge_`, sorted.
pub const MACHINERY: &[&str] = &[
    "accept_hint",
    "advise",
    "do",
    "exec_tool",
    "fact",
    "files",
    "keys",
    "large_files",
    "lock",
    "new_files",
    "once",
    "pinned",
    "pkg_deps",
    "related",
    "role",
    "role_files",
    "scope_files",
    "state_file",
    "test_edits",
    "toml_get",
];

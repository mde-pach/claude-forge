//! Spec chapter 04, rules (04.1–04.86, 04.127–04.131), one sub-module per part of the chapter.
//!
//! Not observable: none of the rule behaviours is a pure definition; the ones only partly testable as written are
//! noted at their test.
//!
//! The helpers below are local to the rule modules: they build the small rules and projects these tests share.

mod file_scope;
mod files_run;
mod fix_tests;
mod patterns;
mod tool_settings;

use forge_tests::{Value, json};

/// A `run` enforcement of phase `lint` whose `whole` action is the shell command `shell`.
pub(super) fn shell_run(shell: &str) -> Value {
    json!({"run": {"phase": "lint", "whole": {"shell": shell}}})
}

/// A shell command reporting each line holding `word` in `{files}` as `path:line word found`, exiting 1 when it
/// found one (04.74).
pub(super) fn grep_files_shell(word: &str) -> String {
    format!(
        "out=$(grep -Hn {word} {{files}} | sed 's/^\\([^:]*:[0-9]*\\):.*/\\1 {word} found/'); \
         [ -z \"$out\" ] && exit 0; printf '%s\\n' \"$out\"; exit 1"
    )
}

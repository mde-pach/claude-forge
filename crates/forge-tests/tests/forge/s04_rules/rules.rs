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
mod tool_keys;

use forge_tests::{Project, Run, Value, json};

/// `forge.yaml` removing the bundled `python` pack, so a `.py` file is of the `python` language (its
/// `ecosystem.yaml` loads whether the pack is active or not, 02.39) without the pack's own rules and tools running.
pub(super) fn without_python(p: &Project) {
    p.forge_yaml("packs:\n  remove: [python]\n");
}

/// A rule: `description`, the one `enforce` entry, and a `match` case `sample` (04.82) written at `src/a.txt` (in
/// the rule's scope, also where a test narrows it to `src/**`).
pub(super) fn rule_with(description: &str, enforce: Value, sample: &str) -> Value {
    json!({
        "description": description,
        "enforce": [enforce],
        "tests": {"match": [{"files": {"src/a.txt": sample}}]},
    })
}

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

/// Commits everything as the base of a commit check.
pub(super) fn base(p: &Project) {
    p.commit("base");
}

/// `forge apply --yes`, which must succeed: the record the hooks judge with (09.21).
#[track_caller]
pub(super) fn applied(p: &Project) {
    p.forge(["apply", "--yes"]).success();
}

/// The texts of a `--json` run report's notes, one per line.
#[track_caller]
pub(super) fn notes_text(run: &Run) -> String {
    run.notes()
        .iter()
        .map(|n| n["text"].as_str().unwrap_or_default().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `forge pack test <id> --json`: one JSON object per case (02.67).
pub(super) fn pack_test(p: &Project, id: &str) -> Run {
    p.forge(["pack", "test", id, "--json"])
}

/// `rule` without its field `key`.
pub(super) fn drop_field(rule: &mut Value, key: &str) {
    if let Some(map) = rule.as_object_mut() {
        map.remove(key);
    }
}

/// Appends an enforcement entry to `rule`'s `enforce`.
pub(super) fn push_enforce(rule: &mut Value, entry: Value) {
    if let Some(list) = rule["enforce"].as_array_mut() {
        list.push(entry);
    }
}

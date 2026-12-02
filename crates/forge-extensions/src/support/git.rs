//! Small shared pieces: git, notes, tool output.

use std::path::Path;
use std::process::{Command, Stdio};

use forge_core::builtin::BuiltinCtx;
use forge_core::{Note, NoteKind};

/// `git <args>` in `root`; None when it cannot run or fails.
pub fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The non-empty lines git prints.
pub fn git_lines(root: &Path, args: &[&str]) -> Vec<String> {
    git(root, args)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The builtin data `name` for the repository (§6.4: the packs' `builtins/<name>.yaml`, the
/// project's `.forge/builtins/<name>.yaml` keys replacing theirs); Err: a Forge failure note.
pub fn data<T: serde::de::DeserializeOwned>(
    opts: &crate::Options,
    ctx: &BuiltinCtx,
    name: &str,
) -> Result<T, Note> {
    crate::support::data_of(opts, &ctx.root, name).map_err(|e| note(ctx, NoteKind::ForgeFailure, e))
}

/// A note for the person about the running rule.
pub fn note(ctx: &BuiltinCtx, kind: NoteKind, text: impl Into<String>) -> Note {
    let n = Note::new(kind, text);
    if ctx.rule.is_empty() {
        n
    } else {
        n.for_rule(ctx.rule.clone())
    }
}

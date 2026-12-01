//! Small shared pieces: git, notes, tool output.

use std::path::Path;
use std::process::{Command, Output, Stdio};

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

/// `git check-attr <attr>` of a path: its value ("unspecified" when unset).
pub fn attr(root: &Path, name: &str, path: &str) -> String {
    git(root, &["check-attr", name, "--", path])
        .and_then(|s| {
            s.lines()
                .next()
                .and_then(|l| l.rsplit_once(": ").map(|(_, v)| v.trim().to_string()))
        })
        .unwrap_or_default()
}

/// The builtin data `name` for the repository (§6.4: the packs' `builtins/<name>.yaml`, the
/// project's `.forge/builtins/<name>.yaml` keys replacing theirs); Err: a Forge failure note.
pub fn data<T: serde::de::DeserializeOwned>(ctx: &BuiltinCtx, name: &str) -> Result<T, Note> {
    forge_packs::builtin_data::read(name, Some(&ctx.root))
        .map_err(|e| note(ctx, NoteKind::ForgeFailure, e))
}

/// One entry (`key`: a tool, a package manager) of the builtin data `name`.
pub fn data_entry<T: serde::de::DeserializeOwned>(
    ctx: &BuiltinCtx,
    name: &str,
    key: &str,
) -> Result<T, Note> {
    match forge_packs::builtin_data::entry(name, key, Some(&ctx.root)) {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Err(note(
            ctx,
            NoteKind::ForgeFailure,
            format!("no {key} in the builtin data {name} (builtins/{name}.yaml)"),
        )),
        Err(e) => Err(note(ctx, NoteKind::ForgeFailure, e)),
    }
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

/// The last non-blank line of a tool's output (stderr first), without ANSI colours.
pub fn last_line(out: &Output) -> String {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let ansi = regex::Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("regex");
    ansi.replace_all(&text, "")
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or("no output")
        .trim()
        .to_string()
}

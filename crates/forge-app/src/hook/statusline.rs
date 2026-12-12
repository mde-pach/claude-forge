//! `forge statusline` (11.43, 11.44): the person's status line segment, from the session store and the notes file
//! only; it never plans and never clears a note.

use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_core::output::NoteKind;
use forge_core::world::World;
use serde_json::Value;

use crate::hook::scope::{Level, resolve_at};
use crate::hook::turn::LastStop;

/// The segment for Claude Code's status line input `input` (its `session_id` and `workspace.current_dir`); empty
/// outside a project Forge applied.
pub fn statusline(world: &World, input: &[u8]) -> String {
    let v: Value = serde_json::from_slice(input).unwrap_or_default();
    let cwd = v["workspace"]["current_dir"]
        .as_str()
        .or_else(|| v["cwd"].as_str())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let Some(session) = crate::host::wire::session(v["session_id"].as_str()) else {
        return String::new();
    };
    let scope = resolve_at(world, cwd, &session, Level::Project);
    if !scope.applied() {
        return String::new();
    }
    let last = scope.store.load().map(|s| s.turn.last_stop()).unwrap_or_default();
    let notes = scope.notes.read();
    let has = |kind: NoteKind| notes.iter().any(|n| n.kind == kind);
    let unchecked: BTreeSet<String> = notes
        .iter()
        .filter(|n| matches!(n.kind, NoteKind::MissingTool | NoteKind::NotEnforced))
        .map(|n| n.subject.as_ref().map_or_else(|| n.text.clone(), ToString::to_string))
        .collect();
    let line = match last {
        LastStop::Blocked => "forge ✗ stop blocked".to_owned(),
        LastStop::Left => "forge ✗ findings left (forge check)".to_owned(),
        LastStop::Clear if has(NoteKind::ForgeFailure) => "forge ⚠ failed (forge status)".to_owned(),
        LastStop::Clear if !unchecked.is_empty() => format!("forge ◐ {} not checked here", unchecked.len()),
        LastStop::Clear => "forge ●".to_owned(),
    };
    format!("{line}\n")
}

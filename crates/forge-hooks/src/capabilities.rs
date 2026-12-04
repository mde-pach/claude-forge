//! Capabilities (§20.3, §20.5): at each moment of `lifecycle/moments.yaml` (a prompt, a task the
//! agent starts, …), the active, available capabilities not given yet this session are put to the
//! capability engine, which reads the task's digest; the selected ones are that hook's
//! `additionalContext`. Failures never reach the agent and never hold the
//! prompt: nothing is selected, and the person may get a note.

use std::path::PathBuf;

use forge_capabilities::engine::{Candidate, EngineError};
use forge_capabilities::render::{Give, display_name, render, resolve};
use forge_capabilities::{Places, digest, log};
use forge_core::{Note, NoteKind};
use forge_packs::model::{Capability, Deliver};
use forge_packs::moments::Held;

use crate::input::HookInput;
use crate::{Project, Runtime, state};

/// `<session>/capabilities/`: what this session was given.
fn dir(p: &Project) -> PathBuf {
    p.session_dir.join("capabilities")
}

/// The ids given this session, one per line.
fn given_file(p: &Project) -> PathBuf {
    dir(p).join("given")
}

fn given(p: &Project) -> Vec<String> {
    std::fs::read_to_string(given_file(p))
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `<session>/capabilities/turn`: what the current turn was given, as the agent read it (given
/// again after a compaction).
fn turn_file(p: &Project) -> PathBuf {
    dir(p).join("turn")
}

/// The active capabilities (the hooks' cache).
fn active(rt: &Runtime, p: &Project) -> Vec<Capability> {
    p.rules(&rt.home)
        .map(|c| c.capabilities)
        .unwrap_or_default()
}

/// The capabilities a prompt may still get: active, available here, not given yet this session;
/// in pack-id order.
fn candidates(rt: &Runtime, p: &Project, active: &[Capability]) -> Vec<Capability> {
    let given = given(p);
    let provisioner = forge_tools::Provisioner::new(rt.home.clone());
    let mut out: Vec<Capability> = active
        .iter()
        .filter(|c| !given.contains(&c.id))
        // it would step aside for one given already (§20.5)
        .filter(|c| !c.yields_to.iter().any(|o| given.contains(o)))
        .filter(|c| forge_capabilities::available(c, Some(&provisioner)).is_available())
        .cloned()
        .collect();
    out.sort_by(|a, b| (a.pack.as_str(), a.id.as_str()).cmp(&(b.pack.as_str(), b.id.as_str())));
    out
}

/// The note for the person when the engine gave no answer; `None`: no note (off here).
fn failure_note(e: &EngineError, what: &str) -> Option<Note> {
    let tail = format!("so no capability was selected for this {what}.");
    match e {
        EngineError::Off => None,
        EngineError::Environment(why) => {
            Some(Note::new(NoteKind::Environment, format!("{why}, {tail}")))
        }
        EngineError::Unauthorized => Some(Note::new(
            NoteKind::Setup,
            format!(
                "The capability engine refused its key (401), {tail} Run `forge apply --user` to give it another."
            ),
        )),
        EngineError::Failure(why) => Some(Note::new(
            NoteKind::ForgeFailure,
            format!("Forge: {why}, {tail}"),
        )),
    }
}

fn give<'a>(c: &'a Capability, active: &[Capability]) -> Give<'a> {
    Give {
        id: &c.id,
        name: display_name(c, active),
        description: &c.description,
        text: &c.text,
    }
}

/// The prompt's capabilities, as the agent reads them; `None` when none is given. `new_turn`: the
/// prompt starts a turn (one that continues the turn adds to its selection).
pub(crate) fn on_prompt(
    rt: &Runtime,
    input: &HookInput,
    p: &Project,
    new_turn: bool,
) -> Option<String> {
    if new_turn {
        let _ = std::fs::remove_file(turn_file(p));
    }
    // this hook is UserPromptSubmit's, whatever its input says
    let (request, what) = moments_request(p, input, "UserPromptSubmit")?;
    if !rt.env.capabilities {
        return None;
    }
    give_for(rt, input, p, &request, &what)
}

/// The capabilities the engine selects for `request` (what a moment holds), as
/// the agent reads them; `None` when none is given. `what` names the request in the person's notes.
fn give_for(
    rt: &Runtime,
    input: &HookInput,
    p: &Project,
    request: &str,
    what: &str,
) -> Option<String> {
    let active = active(rt, p);
    let caps = candidates(rt, p, &active);
    if caps.is_empty() {
        return None;
    }
    let transcript = input.transcript_path.as_deref().map(std::path::Path::new);
    let d = digest(
        request,
        transcript,
        &Places {
            root: &p.root,
            home: rt.env.home_dir.as_deref(),
        },
    );
    let cands: Vec<Candidate> = caps
        .iter()
        .map(|c| Candidate {
            id: &c.id,
            statements: &c.relevant,
            threshold: c.threshold(),
        })
        .collect();
    let decisions = match rt.capabilities.select(&d, &cands) {
        Ok(d) => d,
        Err(e) => {
            if let Some(n) = failure_note(&e, what) {
                p.note(&[n]);
            }
            return None;
        }
    };
    let log_file = log::log_path(&p.state);
    for dec in &decisions {
        log::decision(&log_file, &p.session, &dec.id, &dec.values, dec.selected);
    }
    let picked = |id: &str| decisions.iter().any(|d| d.id == id && d.selected);
    let given = given(p);
    // a capability steps aside for a more specific one selected now or given before
    let selected: Vec<&Capability> = caps
        .iter()
        .filter(|c| picked(&c.id))
        .filter(|c| !c.yields_to.iter().any(|o| picked(o) || given.contains(o)))
        .collect();
    let inject: Vec<Give> = selected
        .iter()
        .filter(|c| c.deliver == Deliver::Inject)
        .map(|c| give(c, &active))
        .collect();
    let on_demand: Vec<Give> = selected
        .iter()
        .filter(|c| c.deliver == Deliver::OnDemand)
        .map(|c| give(c, &active))
        .collect();
    let r = render(&inject, &on_demand);
    if !r.as_lines.is_empty() {
        p.note(&[Note::new(
            NoteKind::Environment,
            format!(
                "Capabilities given as a line to load rather than their text, the {what}'s capabilities being over 8,000 characters together: {}.",
                r.as_lines.join(", ")
            ),
        )]);
    }
    if !r.left_out.is_empty() {
        p.note(&[Note::new(
            NoteKind::Environment,
            format!(
                "Capabilities left out of a {what}, its capabilities being over 8,000 characters together: {}.",
                r.left_out.join(", ")
            ),
        )]);
    }
    if r.given.is_empty() {
        return None;
    }
    if state::ensure_dir(&dir(p)) {
        for id in &r.given {
            state::append_line(&given_file(p), id);
        }
        let mut turn = std::fs::read_to_string(turn_file(p)).unwrap_or_default();
        if !turn.is_empty() {
            turn.push_str("\n\n");
        }
        turn.push_str(&r.text);
        state::write_atomic(&turn_file(p), turn.as_bytes());
    }
    Some(r.text)
}

/// `<session>/capabilities/kept/<moment>/<key>`: text a moment kept for a later one.
fn kept_file(p: &Project, moment: &str, key: &str) -> PathBuf {
    let safe = !key.is_empty()
        && key.len() <= 64
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let name = if safe {
        key.to_string()
    } else {
        use sha2::{Digest, Sha256};
        Sha256::digest(key.as_bytes())[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    dir(p).join("kept").join(moment).join(name)
}

/// `<session>/capabilities/once`: the keys of the moments that hold once per session and held,
/// one per line.
fn once_file(p: &Project) -> PathBuf {
    dir(p).join("once")
}

/// The request the moments (§20.5) about this hook input hold, joined, and the first one's name
/// for the person's notes; text a moment keeps is kept. A request held once already this
/// session is left out.
fn moments_request(p: &Project, input: &HookInput, event: &str) -> Option<(String, String)> {
    let kept = |m: &str, k: &str| std::fs::read_to_string(kept_file(p, m, k)).ok();
    let done = std::fs::read_to_string(once_file(p)).unwrap_or_default();
    let mut texts: Vec<String> = Vec::new();
    let mut what = String::new();
    for m in forge_packs::moments::MOMENTS
        .iter()
        .filter(|m| m.about(event, input.tool()))
    {
        for held in m.read(&input.raw, &kept) {
            match held {
                Held::Keep { key, text } => {
                    let f = kept_file(p, &m.id, &key);
                    if f.parent().is_some_and(state::ensure_dir) {
                        state::write_atomic(&f, text.as_bytes());
                    }
                }
                Held::Request { text, once } => {
                    if let Some(k) = &once {
                        if done.lines().any(|l| l == k) || !state::ensure_dir(&dir(p)) {
                            continue;
                        }
                        state::append_line(&once_file(p), k);
                    }
                    if what.is_empty() {
                        what = m.id.replace('-', " ");
                    }
                    texts.push(text);
                }
            }
        }
    }
    (!texts.is_empty()).then(|| (texts.join("\n\n"), what))
}

/// A moment other than the prompt (§20.5): the capabilities the engine selects for what it
/// holds, as the agent reads them.
pub(crate) fn on_moment(rt: &Runtime, input: &HookInput, p: &Project) -> Option<String> {
    let event = input.hook_event_name.as_deref().unwrap_or("");
    let (request, what) = moments_request(p, input, event)?;
    if !rt.env.capabilities {
        return None;
    }
    give_for(rt, input, p, &request, &what)
}

/// After a compaction (SessionStart `compact`): the current turn's capabilities again, as the
/// agent read them. Text a hook injected does not survive a compaction (§20.9).
pub(crate) fn after_compaction(rt: &Runtime, p: &Project) -> Option<String> {
    if !rt.env.capabilities {
        return None;
    }
    std::fs::read_to_string(turn_file(p))
        .ok()
        .filter(|t| !t.trim().is_empty())
}

/// For the refusal of a `claude-forge` command other than `use` (`--help`, `list`): what the
/// agent can load, which is only what it was given; `None` when capabilities are off here.
pub(crate) fn given_line(rt: &Runtime, p: &Project) -> Option<String> {
    if !rt.env.capabilities {
        return None;
    }
    let lead = "The capabilities you can load were selected for this task as it went, and none is listed beyond them:";
    let active = active(rt, p);
    let given: Vec<&Capability> = given(p)
        .iter()
        .filter_map(|id| active.iter().find(|c| &c.id == id))
        .collect();
    let named = |deliver: Deliver, f: &dyn Fn(&str) -> String| -> Vec<String> {
        given
            .iter()
            .filter(|c| c.deliver == deliver)
            .map(|c| f(display_name(c, &active)))
            .collect()
    };
    let load = named(Deliver::OnDemand, &|n| format!("`claude-forge use {n}`"));
    let full = named(Deliver::Inject, &|n| n.to_string());
    let mut line = match load.is_empty() {
        true => format!("{lead} none so far."),
        false => format!("{lead} {}.", load.join(", ")),
    };
    if !full.is_empty() {
        line.push_str(&format!(
            " Already given to you in full, nothing to load: {}.",
            full.join(", ")
        ));
    }
    Some(line)
}

/// PreToolUse of a Bash command that loads capabilities (`claude-forge use <name>`): each load
/// is logged (§20.7), by the id its name resolves to among the active capabilities.
pub(crate) fn record_loads(rt: &Runtime, p: &Project, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let active = active(rt, p);
    let log_file = log::log_path(&p.state);
    for n in names {
        if let Some(c) = resolve(n, &active) {
            log::load(&log_file, &p.session, &c.id);
        }
    }
}

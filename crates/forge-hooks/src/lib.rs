//! Layer 5 of Forge: the session (spec chapter 09).
//!
//! `forge hook <event>` calls [`run`] with the event's word and Claude Code's JSON on stdin. The input is parsed
//! once at the edge (`wire`, the only module that knows Claude Code's JSON) into an [`Envelope`]; the scope is
//! resolved once; the session store is read once; `decide` returns a response and effects for that one event;
//! the runtime performs the effects; the response is rendered once. A failure inside Forge becomes a
//! `forge-failure` note and no opinion: it never denies, asks or blocks (09.108).

mod budgets;
mod cache;
mod decide;
mod engine;
mod error;
mod event;
mod notes;
mod response;
mod review;
mod runtime;
mod scope;
mod snapshot;
mod store;
mod turn;
mod wire;

use std::panic::AssertUnwindSafe;

use forge_core::output::{Note, NoteKind};
use forge_core::world::World;
use forge_core::world::env::Forced;

pub use crate::budgets::{Budgets, TextCap};
pub use crate::decide::{EnvFile, Rewake, Settings, Terminal};
pub use crate::engine::{Engine, UnitViewsOf};
pub use crate::error::HookError;
pub use crate::event::EventName;
pub use crate::notes::{NoteStore, RecordedNote};
pub use crate::scope::Level;
pub use crate::wire::Emitted;

use crate::decide::{Ctx, Fixed, decide};
use crate::event::Envelope;
use crate::response::Response;
use crate::review::Attendance;
use crate::runtime::Live;
use crate::runtime::planning::{Cells, Planning};
use crate::scope::{Applied, Scope};

/// The entrypoint of `claude -p`, which runs an asynchronous hook in the foreground unless its input is streamed
/// (09.68).
const PRINT_ENTRYPOINT: &str = "sdk-cli";

/// The terminals that read OSC 9 (09.101).
const OSC9_TERMINALS: &[&str] = &["iTerm.app", "WezTerm"];

impl Settings {
    /// The settings in `world`'s environment, with the version launcher's note when it gave one (09.30).
    pub fn of(world: &World, launcher: Option<&Note>) -> Settings {
        let env = &world.env;
        Settings {
            ask_review: env.ask_review().unwrap_or(Forced::Auto),
            edit_typecheck: env.edit_typecheck().unwrap_or(Forced::Auto),
            attendance: Attendance::of(env.claude_code_entrypoint()),
            rewake: if env.claude_code_entrypoint() == Some(PRINT_ENTRYPOINT) {
                Rewake::ForegroundUnlessStreaming
            } else {
                Rewake::Background
            },
            terminal: if env
                .term_program()
                .is_some_and(|t| OSC9_TERMINALS.contains(&t))
            {
                Terminal::Osc9
            } else {
                Terminal::Osc777
            },
            env_file: if env.claude_env_file().is_some() {
                EnvFile::Given
            } else {
                EnvFile::Absent
            },
            launcher_note: launcher.map(|n| n.text.clone()),
        }
    }
}

/// One hook call, as `forge hook` hands it over.
#[derive(Debug, Clone, Copy)]
pub struct HookInput<'a> {
    /// The level whose entry runs (`--user` or not).
    pub level: Level,
    /// The word `forge hook` was given (`pre-tool`, `stop`, …).
    pub event: &'a str,
    /// Claude Code's input on stdin.
    pub stdin: &'a [u8],
    /// The version launcher's note, when it ran this Forge instead of the version the record pins (12.26–12.29):
    /// SessionStart shows its text to the person as its message (09.30). The composition root records it.
    pub launcher: Option<&'a Note>,
}

/// Answers one hook call. Unknown events and unreadable input get no opinion (09.4, 09.6). The process exits with
/// [`Emitted::code`] after printing [`Emitted::stdout`] and [`Emitted::stderr`].
pub fn run(world: &World, engine: Engine<'_>, input: HookInput<'_>) -> Emitted {
    let HookInput {
        level,
        event,
        stdin,
        launcher,
    } = input;
    let none = |claude_event: &str| wire::render(&Response::NoOpinion, claude_event);
    let Some(name) = EventName::parse(event) else {
        return none("");
    };
    let Some(envelope) = wire::parse(name, stdin) else {
        return none(name.default_claude_event());
    };
    let scope = scope::resolve(world, &envelope, level);
    let mut budgets = Budgets::SPEC;
    if let Ok(Some(d)) = world.env.snapshot_timeout() {
        budgets.bash_snapshot = d;
    }
    let settings = Settings::of(world, launcher);
    let fixed = Fixed {
        settings: &settings,
        budgets: &budgets,
        now: world.clock.since_epoch().as_secs(),
    };
    let answered = std::panic::catch_unwind(AssertUnwindSafe(|| {
        answer(world, engine, &scope, &envelope, &fixed)
    }));
    let (response, notes) = answered.unwrap_or_else(|_| {
        (
            Response::NoOpinion,
            vec![Note::new(
                NoteKind::ForgeFailure,
                format!("The {name} hook failed inside Forge."),
            )],
        )
    });
    if !notes.is_empty() {
        let _ = scope.notes.record(&notes, fixed.now, budgets.notes);
    }
    wire::render(&response, &envelope.claude_event)
}

/// Whether the session store is used here: a project or user level whose record exists, or the user level.
fn keeps_state(scope: &Scope) -> bool {
    scope
        .project
        .as_ref()
        .is_some_and(|p| p.applied == Applied::Yes)
        || scope.level == Level::User
}

/// Decides and performs one event: the store locked while deciding quick events, else only while applying.
fn answer(
    world: &World,
    engine: Engine<'_>,
    scope: &Scope,
    envelope: &Envelope,
    fixed: &Fixed<'_>,
) -> (Response, Vec<Note>) {
    let mut notes = Vec::new();
    let stateful = keeps_state(scope);
    let mut lock = None;
    if stateful && envelope.name.locks_while_deciding() {
        match scope.store.lock() {
            Ok(l) => lock = Some(l),
            Err(e) => notes.push(Note::new(
                NoteKind::ForgeFailure,
                format!("The session store could not be locked: {e}"),
            )),
        }
    }
    let state = if stateful {
        scope.store.load().unwrap_or_else(|e| {
            notes.push(Note::new(
                NoteKind::ForgeFailure,
                format!("The session store could not be read: {e}"),
            ));
            store::SessionState::default()
        })
    } else {
        store::SessionState::default()
    };
    let cells = Cells::default();
    let planning = Planning::new(world, engine, scope, &cells);
    let live = Live::new(&planning, envelope, &state, fixed.budgets);
    let ctx = Ctx {
        env: envelope,
        scope,
        state: &state,
        ports: &live,
        fixed,
    };
    let decision = decide(&ctx);
    if !decision.effects.is_empty() && lock.is_none() && stateful {
        lock = scope.store.lock().ok();
    }
    notes.extend(runtime::perform(&live, decision.effects));
    drop(lock);
    if let Some(plan) = planning.read_session() {
        notes.extend(
            plan.config_notes
                .iter()
                .map(|t| Note::new(NoteKind::Config, t.clone())),
        );
    }
    (decision.response, notes)
}

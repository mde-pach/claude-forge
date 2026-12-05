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
pub use crate::decide::{EnvFile, Settings, Terminal};
pub use crate::engine::{Engine, UnitViewsOf};
pub use crate::error::HookError;
pub use crate::event::EventName;
pub use crate::scope::Level;
pub use crate::wire::Emitted;

use crate::decide::{Ctx, Fixed, decide};
use crate::event::Envelope;
use crate::response::Response;
use crate::review::Attendance;
use crate::runtime::Live;
use crate::runtime::planning::{Cells, Planning};
use crate::scope::{Applied, Scope};

/// The terminals that read OSC 9 (09.101).
const OSC9_TERMINALS: &[&str] = &["iTerm.app", "WezTerm"];

impl Settings {
    /// The settings in `world`'s environment.
    pub fn of(world: &World) -> Settings {
        let env = &world.env;
        let launcher_note = env
            .launched_version()
            .filter(|v| *v != forge_core::FORGE_VERSION)
            .map(|v| {
                format!(
                    "This session runs Forge {}, not the version {v} the launcher was asked for.",
                    forge_core::FORGE_VERSION
                )
            });
        Settings {
            ask_review: env.ask_review().unwrap_or(Forced::Auto),
            attendance: Attendance::of(env.claude_code_entrypoint()),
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
            launcher_note,
        }
    }
}

/// Answers one hook call: `event` is the word `forge hook` was given (`pre-tool`, `stop`, …), `stdin` Claude
/// Code's input, `level` the level whose entry runs. Unknown events and unreadable input get no opinion (09.4,
/// 09.6). The process exits with [`Emitted::code`] after printing [`Emitted::stdout`] and [`Emitted::stderr`].
pub fn run(world: &World, engine: Engine<'_>, level: Level, event: &str, stdin: &[u8]) -> Emitted {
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
    let settings = Settings::of(world);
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
    (decision.response, notes)
}

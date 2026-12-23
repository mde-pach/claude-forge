//! The type service as the session uses it (09.29, 09.39, 09.66–09.68, 09.102): its one starter launched detached at
//! SessionStart and at Stop (it starts the service when none answers, registers the session and loads every type
//! unit of the plan), then waited for within the hook's budget, which never bounds the start; told the files a new
//! turn found changed, asked after an edit (never started then), and left at SessionEnd.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use forge_check::{Before, TurnStart};
use forge_core::output::{Note, NoteKind};
use forge_core::world::env::Switch;
use forge_core::world::proc::Invocation;
use forge_project::model::ScopePath;
use forge_project::packs::Catalog;
use forge_project::packs::model::items::Phase;
use forge_sdk::types::{DiagFile, Diagnostic};
use forge_services::CallError;
use forge_services::policy::{WAITS, Waits};
use forge_services::server::ServerName;
use forge_services::types::client::{TypesClient, TypesError, label};

use super::Live;
use crate::hook::decide::{TypeAnswer, TypesEffect};
use crate::hook::error::HookError;
use crate::hook::scope::Project;

/// A hook asks a type service briefly: a ping, a registration.
const HOOK_WAITS: Waits = Waits { ping: Duration::from_millis(300), question: Duration::from_secs(2), ..WAITS };

/// The directory, under the session store, holding the base copies one type check compares with.
const COPIES: &str = "types";

/// The running type service's client for `unit`, asking within `waits`; never a start.
fn client(live: &Live<'_>, unit: &str, waits: Waits) -> Option<TypesClient> {
    live.stages.project().runtime(live.ctx.exe).types_client(unit, waits)
}

/// Tells the type service what `effect` says: the session registered and its units loaded, files changed, the
/// session gone.
pub(super) fn tell(live: &Live<'_>, effect: &TypesEffect, notes: &mut Vec<Note>) {
    let Some(project) = &live.scope.project else {
        return;
    };
    let session = live.env.session.as_str();
    match effect {
        TypesEffect::Start => {
            if let Some(note) = start(live, project, session) {
                forge_core::output::record(notes, note);
            }
        }
        TypesEffect::Changed(paths) => {
            let used = live.snapshot().is_ok_and(|s| !s.type_units.is_empty());
            if let Some(client) = client(live, "", HOOK_WAITS).filter(|_| used) {
                let _ = client.changed(paths);
            }
        }
        TypesEffect::Unregister => {
            let used = live.snapshot().is_ok_and(|s| !s.type_units.is_empty());
            if let Some(client) = client(live, "", HOOK_WAITS).filter(|_| used) {
                let _ = client.unregister(session);
            }
        }
    }
}

/// Launches the one starter detached (`forge serve start types <session>`: it starts the service when none answers,
/// under its supervision record's lock and its own start wait, a start in progress waited for, never doubled; then
/// registers the session with the service that answers with the wanted fingerprint and loads every type unit of the
/// plan with the configuration it prepares, 06.124), and waits, within the type-service start budget, which bounds
/// this wait only, never the start, for that service to answer with each of `units` loaded (09.29). Whether it
/// answered in time; `FORGE_SERVERS=off` never starts one. The note that it could not be launched.
fn launch(live: &Live<'_>, project: &Project, session: &str, units: &[String]) -> Result<bool, Note> {
    let world = live.world;
    if world.env.servers() == Switch::Off {
        return Ok(false);
    }
    let inv = Invocation::new(live.ctx.exe).args(ServerName::start_types_args(session)).cwd(&project.root);
    if let Err(e) = world.proc.spawn_detached(&inv) {
        return Err(Note::new(NoteKind::Machine, format!("{} could not be started: {e}", label_of())));
    }
    let runtime = live.stages.project().runtime(live.ctx.exe);
    let until = std::time::Instant::now() + live.budgets.types_start;
    loop {
        if runtime.types_answer(units, HOOK_WAITS) {
            return Ok(true);
        }
        if std::time::Instant::now() >= until {
            return Ok(false);
        }
        std::thread::sleep(HOOK_WAITS.poll);
    }
}

/// SessionStart (09.29): the starter launched for the session, which it registers. The note that the session is not
/// registered: the service did not answer within the budget.
fn start(live: &Live<'_>, project: &Project, session: &str) -> Option<Note> {
    match launch(live, project, session, &[]) {
        Ok(true) => None,
        Err(note) => Some(note),
        Ok(false) if live.world.env.servers() == Switch::Off => None,
        Ok(false) => Some(Note::new(
            NoteKind::Machine,
            format!(
                "{} did not answer within {} s of the session's start, so the session is not registered with it; the next session start registers it.",
                label_of(),
                live.budgets.types_start.as_secs()
            ),
        )),
    }
}

/// Stop (09.29, 06.126): when an active rule needs the type service, its starter launched as at SessionStart, so a
/// service that idled, crashed or runs with another configuration is started and every type unit loaded; the run
/// waits for it within the hook's budget only. A code question the service cannot answer then is skipped with its
/// note (08.29).
pub(super) fn before_stop(live: &Live<'_>) {
    let (Some(project), Ok(snapshot)) = (&live.scope.project, live.snapshot()) else {
        return;
    };
    if !snapshot.type_units.is_empty() {
        let _ = launch(live, project, live.env.session.as_str(), &snapshot.type_units);
    }
}

/// How a note starts with the service: `The type service`.
fn label_of() -> String {
    let text = label();
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The language name a type-service tool serves (`serve.types.language`): what its service is asked with.
fn service_language(catalog: &Catalog, tool: &forge_core::ids::ToolId) -> Option<String> {
    Some(catalog.tool(tool)?.serve.as_ref()?.types.as_ref()?.language.clone())
}

/// One diagnostic as the agent reads it, on one line.
fn line(d: &Diagnostic) -> String {
    let code = d.code.as_ref().map(|c| format!(" [{c}]")).unwrap_or_default();
    format!("{}:{}:{}: {}{code}", d.path, d.line, d.column, d.message.replace('\n', " "))
}

/// Base copies written for one check, removed when it ends.
struct Copies {
    dir: PathBuf,
}

impl Drop for Copies {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        if let Some(parent) = self.dir.parent() {
            // Another check's copies may still be there: only an empty directory goes.
            let _ = std::fs::remove_dir(parent);
        }
    }
}

impl Copies {
    fn write(&self, path: &str, bytes: &[u8]) -> Option<PathBuf> {
        let at = self.dir.join(path);
        forge_core::fs::write_atomic(&at, bytes, forge_core::fs::Mode::Private).ok().map(|()| at)
    }
}

/// The files of each (unit, service language) whose type check asks that unit's service: a file an active rule's
/// `typecheck` run judges, of a language a type-service tool serves (09.66).
fn asked(live: &Live<'_>, files: &[String]) -> Result<BTreeMap<(String, String), Vec<String>>, HookError> {
    let plan = live.stages.plan()?;
    let facts = live.stages.facts()?;
    let catalog = live.stages.catalog()?;
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for f in files {
        let at = ScopePath::Repository(f);
        // a rule's units are where it binds someone (`PlannedRule::units`)
        let langs =
            plan.rules().filter_map(|r| r.at_path(facts, f)).filter(|u| u.scope.contains(facts, at)).filter_map(|u| {
                let (tool, _) = u.scope.language()?.types.as_ref()?;
                // Only the project's own type checker's errors (09.66): a typecheck run of the tool the service runs.
                let checks = u.enforcements.iter().any(|e| {
                    e.in_effect() && e.enforcement.runs_phase(Phase::Typecheck) && e.enforcement.tools().contains(&tool)
                });
                checks.then(|| Some((facts.units().get(u.unit).dir().to_owned(), service_language(catalog, tool)?)))?
            });
        for key in langs {
            let list = out.entry(key).or_default();
            if !list.contains(f) {
                list.push(f.clone());
            }
        }
    }
    Ok(out)
}

/// The new type errors of `files` against the turn's base (HEAD without a turn), from the running services only
/// (09.66, 09.67): a service not running, or still loading the language, says nothing.
pub(super) fn errors(live: &Live<'_>, files: &[String], base: Option<&TurnStart>) -> Result<TypeAnswer, HookError> {
    live.project()?;
    let mut answer = TypeAnswer::default();
    let asked = asked(live, files)?;
    if asked.is_empty() {
        return Ok(answer);
    }
    let copies = Copies { dir: live.scope.store.dir().join(COPIES).join(std::process::id().to_string()) };
    let waits = Waits { question: live.budgets.types_answer, ..HOOK_WAITS };
    for ((unit, lang), files) in asked {
        let Some(client) = client(live, &unit, waits) else {
            continue;
        };
        match client.ping() {
            Ok(status) if !status.loading.contains(&lang) => {}
            Ok(_) | Err(_) => continue,
        }
        let mut diag = Vec::new();
        for f in &files {
            let base = match live.before(f, base)? {
                Before::Content(held) => copies.write(f, held.bytes()),
                Before::Absent => None,
                // which of its errors are new cannot be told
                Before::Unknown { .. } => continue,
            };
            diag.push(DiagFile { path: f.clone(), base });
        }
        if diag.is_empty() {
            continue;
        }
        match client.diagnostics(&lang, &diag) {
            Ok(found) => answer.lines.extend(found.iter().map(line)),
            // a unit no starter handed the service is silent: the next Stop or check loads it (09.67)
            Err(
                TypesError::Call(CallError::NotRunning(_))
                | TypesError::Loading
                | TypesError::Stopping
                | TypesError::NotLoaded(_),
            ) => {}
            Err(e) => answer.notes.push(e.note()),
        }
    }
    Ok(answer)
}

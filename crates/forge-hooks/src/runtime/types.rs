//! The type service as the session uses it (09.29, 09.39, 09.66–09.68, 09.102): registered with at SessionStart
//! (started detached when none answers, then waited for briefly so the session is registered in that same
//! SessionStart), told the files a new turn found changed, asked after an edit (never started then), and left at
//! SessionEnd.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use forge_core::output::{Note, NoteKind};
use forge_core::world::env::Switch;
use forge_core::world::proc::Invocation;
use forge_model::{Audience, Effect as InEffect, ScopePath};
use forge_packs::Catalog;
use forge_packs::model::items::{Enforcement, Phase};
use forge_sdk::types::{DiagFile, Diagnostic};
use forge_services::lock::StartLock;
use forge_services::policy::{WAITS, Waits};
use forge_services::server::{Place, ServerName};
use forge_services::types::Weigh;
use forge_services::types::client::{TypesClient, TypesError, label};
use serde_json::Value;

use super::Live;
use crate::decide::{TypeAnswer, TypesEffect};
use crate::error::HookError;
use crate::scope::Project;
use crate::store::private_dir;
use crate::turn::TurnBase;

/// A hook asks a type service briefly: a ping, a registration.
const HOOK_WAITS: Waits = Waits {
    ping: Duration::from_millis(300),
    question: Duration::from_secs(2),
    ..WAITS
};

/// The directory, under the session store, holding the base copies one type check compares with.
const COPIES: &str = "types";

/// A unit's type service: its name, its place, its client.
struct Service {
    unit: String,
    name: ServerName,
    place: Place,
    client: TypesClient,
}

impl Service {
    fn of(live: &Live<'_>, project: &Project, unit: &str, waits: Waits) -> Option<Service> {
        let world = live.planning.world;
        let name = ServerName::Types {
            unit: unit.to_owned(),
        };
        let place = Place::of(&world.home, &project.root, &name, &world.env.tmpdir()).ok()?;
        let client = TypesClient::new(place.socket.as_ref()?, waits);
        Some(Service {
            unit: unit.to_owned(),
            name,
            place,
            client,
        })
    }
}

/// Tells each unit's type service what `effect` says.
pub(super) fn tell(live: &Live<'_>, effect: &TypesEffect, notes: &mut Vec<Note>) {
    let Some(project) = &live.planning.scope.project else {
        return;
    };
    let units = match effect {
        TypesEffect::Start(units) => units.clone(),
        TypesEffect::Changed(_) | TypesEffect::Unregister => live
            .planning
            .session()
            .map(|s| s.type_units.clone())
            .unwrap_or_default(),
    };
    let session = live.env.session.as_str();
    for unit in units {
        let Some(service) = Service::of(live, project, &unit, HOOK_WAITS) else {
            continue;
        };
        match effect {
            TypesEffect::Start(_) => notes.extend(start(live, &service, session)),
            TypesEffect::Changed(paths) => {
                let _ = service.client.changed(paths);
            }
            TypesEffect::Unregister => {
                let _ = service.client.unregister(session);
            }
        }
    }
}

/// Registers the session with a unit's type service (09.29). One that does not answer is started detached under
/// its start lock (a start in progress is waited for, never doubled), then waited for within the SessionStart
/// budget and registered with; `FORGE_SERVERS=off` never starts one.
fn start(live: &Live<'_>, service: &Service, session: &str) -> Option<Note> {
    let world = live.planning.world;
    if world.env.servers() == Switch::Off || service.client.register(session).is_ok() {
        return None;
    }
    let clock = &world.clock;
    let until = clock.instant() + live.budgets.types_start;
    let lock = StartLock::take(&service.place.lock, &world.proc, until, &HOOK_WAITS).ok();
    if lock.is_some() && service.client.ping().is_err() {
        let inv = Invocation::new(live.planning.engine.forge)
            .args(service.name.serve_args())
            .cwd(&service.place.root);
        if let Err(e) = world.proc.spawn_detached(&inv) {
            return Some(Note::new(
                NoteKind::Machine,
                format!("{} could not be started: {e}", label_of(&service.unit)),
            ));
        }
    }
    while clock.instant() < until {
        if service.client.register(session).is_ok() {
            return None;
        }
        std::thread::sleep(HOOK_WAITS.poll);
    }
    drop(lock);
    service.client.register(session).err().map(|_| {
        Note::new(
            NoteKind::Machine,
            format!(
                "{} did not answer within {} s of the session's start, so the session is not registered with it; the next session start registers it.",
                label_of(&service.unit),
                live.budgets.types_start.as_secs()
            ),
        )
    })
}

/// How a note starts with a unit's service: `The type service of <unit>`.
fn label_of(unit: &str) -> String {
    let text = label(unit);
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The language name a type-service tool serves (`serve.types.language`): what its service is asked with.
fn service_language(catalog: &Catalog, tool: &forge_core::ids::ToolId) -> Option<String> {
    catalog
        .tool(tool)?
        .serve
        .as_ref()?
        .get("types")?
        .get("language")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// One diagnostic as the agent reads it.
fn line(d: &Diagnostic) -> String {
    let code = d
        .code
        .as_ref()
        .map(|c| format!(" [{c}]"))
        .unwrap_or_default();
    format!("{}:{}:{}: {}{code}", d.path, d.line, d.column, d.message)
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
        private_dir(at.parent()?).ok()?;
        std::fs::write(&at, bytes).ok().map(|()| at)
    }
}

/// The files of each (unit, service language) whose type check asks that unit's service: a file an active rule's
/// `typecheck` run judges, of a language a type-service tool serves (09.66).
fn asked(
    live: &Live<'_>,
    files: &[String],
) -> Result<BTreeMap<(String, String), Vec<String>>, HookError> {
    let plan = live.planning.plan()?;
    let facts = live.planning.facts()?;
    let catalog = live.planning.catalog()?;
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for f in files {
        let at = ScopePath::Repository(f);
        let langs = plan
            .rules()
            .filter(|r| r.binding.audience() != Audience::Nobody)
            .filter_map(|r| r.at_path(facts, f))
            .filter(|u| {
                u.scope.contains(facts, at)
                    && u.enforcements.iter().any(|e| {
                        !matches!(e.effect, InEffect::NotInEffect(_))
                            && matches!(e.enforcement, Enforcement::Run(r) if r.phase == Phase::Typecheck)
                    })
            })
            .filter_map(|u| {
                let (tool, _) = u.scope.language()?.types.as_ref()?;
                Some((facts.units().get(u.unit).dir().to_owned(), service_language(catalog, tool)?))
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
pub(super) fn errors(
    live: &Live<'_>,
    files: &[String],
    base: Option<&TurnBase>,
) -> Result<TypeAnswer, HookError> {
    let project = live.project()?;
    let mut answer = TypeAnswer::default();
    let asked = asked(live, files)?;
    if asked.is_empty() {
        return Ok(answer);
    }
    let copies = Copies {
        dir: live
            .planning
            .scope
            .store
            .dir()
            .join(COPIES)
            .join(std::process::id().to_string()),
    };
    let waits = Waits {
        question: live.budgets.types_answer,
        ..HOOK_WAITS
    };
    for ((unit, lang), files) in asked {
        let Some(service) = Service::of(live, project, &unit, waits) else {
            continue;
        };
        match service.client.ping() {
            Ok(status) if !status.loading.contains(&lang) => {}
            Ok(_) | Err(_) => continue,
        }
        let mut diag = Vec::new();
        for f in &files {
            let base = match live.base_text(f, base)? {
                Some(bytes) => copies.write(f, &bytes),
                None => None,
            };
            diag.push(DiagFile {
                path: f.clone(),
                base,
            });
        }
        match service.client.diagnostics(&lang, &diag, Weigh::Errors) {
            Ok(found) => answer.lines.extend(found.iter().map(line)),
            Err(TypesError::NotRunning(_) | TypesError::Loading | TypesError::Stopping) => {}
            Err(e) => answer.notes.push(e.note()),
        }
    }
    Ok(answer)
}

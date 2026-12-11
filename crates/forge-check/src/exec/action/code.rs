//! Engine functions and pack extensions run as actions (08.57–08.61): given an action request of only what they
//! declared, their response read as the run reads it.

use std::collections::BTreeMap;

use forge_core::ids::ToolId;
use forge_core::output::{Finding, Location, Note, NoteSubject, Severity};
use forge_packs::model::code::{BuiltinRef, CodeRef, RunsAt, kind};
use forge_sdk::action::{
    ActionRequest, ActionResponse, Attribution, Coverage as ReqCoverage, Location as ReqLocation, Outcome,
    ResolvedTool, RuleRef, ToolSlot, Trigger, UnitRequest,
};
use forge_sdk::data::DataSet;
use serde_json::{Map, Value};

use super::{Ended, Performed, Reading, Readout, failure, repo_path};
use crate::change::Coverage;
use crate::exec::{Exec, Job};
use crate::outcome::Skip;

/// Runs an engine function: it reads the catalog itself; it is given its unit's roles and the tool its
/// `with: {tool}` names.
pub(super) fn function(
    exec: &Exec<'_>,
    job: &Job<'_>,
    function: &BuiltinRef,
    with: &Map<String, Value>,
    files: &[String],
) -> Performed {
    let tools = with.get("tool").and_then(Value::as_str).and_then(|t| ToolId::parse(t).ok());
    let (roles, tools) = (job.unit.roles.keys().cloned().collect(), tools.into_iter().collect());
    let declared = Declared { data: Vec::new(), roles, tools };
    let request = request(exec, job, files, with, &declared);
    let sdk = pack_tools(exec, job, &request);
    let ports = forge_sdk::Ports::of(exec.world, &sdk);
    response(exec, job, exec.functions.call(function.as_str(), &request, &ports))
}

/// Runs a pack extension, given what its code entry declared; one that breaks is Forge's failure.
pub(super) fn extension(
    exec: &Exec<'_>,
    job: &Job<'_>,
    code: &CodeRef<kind::Check>,
    with: &Map<String, Value>,
    files: &[String],
) -> Performed {
    let entry = exec.catalog.code_entry(forge_packs::CodeKind::Check, code.name());
    // A check that does not run at this trigger finds nothing (08.66).
    if entry.and_then(|e| e.runs.as_ref()).is_some_and(|runs| !runs.contains(&runs_at(exec.trigger))) {
        return response(exec, job, ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let declared = entry.map_or_else(Declared::default, |e| Declared {
        data: e.data.iter().map(|d| d.as_str().to_owned()).collect(),
        roles: e.roles.iter().map(|r| r.as_str().to_owned()).collect(),
        tools: e.tools.clone(),
    });
    let request = request(exec, job, files, with, &declared);
    let sdk = pack_tools(exec, job, &request);
    let ports = forge_sdk::Ports::of(exec.world, &sdk);
    let call = || exec.functions.call(code.name().as_str(), &request, &ports);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)) {
        Ok(r) => response(exec, job, r),
        Err(_) => Performed::ended(Ended::Failed(failure(job, format!("the extension {} broke", code.name())))),
    }
}

/// The word a check entry's `runs` names `trigger` with.
fn runs_at(trigger: Trigger) -> RunsAt {
    match trigger {
        Trigger::AfterEdit { .. } => RunsAt::AfterEdit,
        Trigger::TurnEnd => RunsAt::TurnEnd,
        Trigger::Commit => RunsAt::Commit,
        Trigger::PullRequest => RunsAt::PullRequest,
        Trigger::FullReport => RunsAt::FullReport,
    }
}

/// The SDK's tool port for one call: the run's resolutions of the tools the request declares.
fn pack_tools<'e>(exec: &Exec<'e>, job: &Job<'_>, request: &ActionRequest) -> forge_tools::sdk::PackTools<'e> {
    let resolved = request
        .tools
        .keys()
        .filter_map(|t| ToolId::parse(t).ok())
        .filter_map(|t| exec.tools.resolve(&job.unit.dir, &t).ok());
    forge_tools::sdk::PackTools::new(exec.tools.specs(), exec.tools.runner(), resolved)
}

/// What an action's code entry declared.
#[derive(Default)]
struct Declared {
    data: Vec<String>,
    roles: Vec<String>,
    tools: Vec<ToolId>,
}

/// The action request of an engine function or pack extension (spec 08 Formats): only what it `declared` (08.57),
/// never an accept entry (08.61).
fn request(
    exec: &Exec<'_>,
    job: &Job<'_>,
    files: &[String],
    with: &Map<String, Value>,
    declared: &Declared,
) -> ActionRequest {
    let unit = &job.unit;
    let mut data = BTreeMap::new();
    for name in &declared.data {
        if let Some(d) = exec.catalog.data(name) {
            data.insert(name.clone(), Value::Object(d.entries.clone().into_iter().collect()));
        }
    }
    let roles = declared
        .roles
        .iter()
        .filter_map(|r| unit.roles.get(r).map(|fs| (r.clone(), fs.iter().map(|f| unit.relative(f)).collect())))
        .collect();
    let tools = declared
        .tools
        .iter()
        .map(|t| {
            let slot = match exec.tools.resolve(&unit.dir, t) {
                Ok(r) => {
                    let (program, args) =
                        r.argv.split_first().map_or((String::new(), Vec::new()), |(p, a)| (p.clone(), a.to_vec()));
                    ToolSlot::Resolved(ResolvedTool {
                        program: program.into(),
                        args,
                        version: r.version.as_ref().map(ToString::to_string),
                    })
                }
                Err(u) => ToolSlot::Unavailable { why: u.to_string() },
            };
            (t.as_str().to_owned(), slot)
        })
        .collect();
    let change = match exec.coverage {
        Coverage::Whole(_) => ReqCoverage::Whole,
        Coverage::Change(c) => ReqCoverage::Change(c.in_unit(&unit.dir)),
    };
    let tmp = exec.scratch.join("calls").join(format!(
        "{}-{}",
        job.rule.id.as_str().replace('/', "-"),
        unit.dir.replace('/', "-")
    ));
    // A call without its own directory still runs; its code reports what it could not write.
    let _ = std::fs::create_dir_all(&tmp);
    ActionRequest {
        at: UnitRequest {
            root: exec.root.to_path_buf(),
            unit: unit.dir.clone(),
            roles,
            facts: unit.facts.clone(),
            dependencies: unit.dependencies.clone(),
            data: DataSet::new(data),
            tools,
            config: declared
                .tools
                .iter()
                .map(|t| {
                    (t.as_str().to_owned(), exec.tools.spec(t).map(forge_tools::config::places).unwrap_or_default())
                })
                .collect(),
            active_rules: unit.active_rules.clone(),
            active_packs: unit.active_packs.clone(),
            settings: unit.settings.clone().unwrap_or(Value::Null),
        },
        rule: RuleRef {
            id: job.rule.id.clone(),
            description: job.rule.description.clone(),
            severity: match crate::exec::rule_severity(job.rule) {
                Severity::Error => forge_sdk::action::Severity::Error,
                Severity::Advice => forge_sdk::action::Severity::Advice,
            },
        },
        trigger: exec.trigger,
        files: files.iter().map(|f| unit.relative(f)).collect(),
        change,
        with: with.clone(),
        downloads: exec.policy.downloads,
        tmp,
        listing: unit.listing.clone(),
    }
}

/// The response of a function or extension, as the run reads it (08.58–08.60).
fn response(exec: &Exec<'_>, job: &Job<'_>, r: ActionResponse) -> Performed {
    let notes = r
        .notes
        .iter()
        .map(|n| Note::new(n.kind.into(), n.text.clone()).about(NoteSubject::Rule(job.rule.id.clone())))
        .collect();
    let at = |p: &str| repo_path(exec, job, p);
    let ended = match r.outcome {
        Outcome::Skipped(why) => Ended::Skipped(Skip::ByAction(why)),
        Outcome::Ran => Ended::Read(Readout {
            findings: r
                .candidates
                .into_iter()
                .map(|c| {
                    let f = Finding::new(job.rule.id.clone(), c.severity.into(), c.message);
                    let f = match c.code {
                        Some(code) => f.with_code(code),
                        None => f,
                    };
                    match c.location {
                        ReqLocation::Line { file, line } => f.at(Location::line(at(&file), line)),
                        ReqLocation::File { file } => f.at(Location::file(at(&file))),
                        ReqLocation::Files { files } => {
                            let mut paths = files.iter().map(|p| Location::file(at(p)));
                            match paths.next() {
                                Some(first) => paths.fold(f.at(first), Finding::also),
                                None => f,
                            }
                        }
                        ReqLocation::Nowhere(_) => f,
                    }
                })
                .collect(),
            status: 0,
            output: String::new(),
            attribution: r.attribution,
            read: Reading::Decided,
            keyed: None,
        }),
    };
    Performed { ended, command: String::new(), notes }
}

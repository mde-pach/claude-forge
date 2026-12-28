//! Engine functions and pack extensions run as actions (08.56–08.61), called through the pack host; their response read
//! as the run reads it.

use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::output::{Finding, Location, Position};
use forge_packs::model::code::{BuiltinRef, CodeRef, kind};
use forge_sdk::Ports;
use forge_sdk::action::{
    ActionRequest, ActionResponse, AsBase, Attribution, BaseRun, Candidate, Change, Coverage as ReqCoverage,
    Location as ReqLocation, NewDependency, Outcome, RuleRef,
};
use forge_tools::config::says::LayerSays;
use serde_json::{Map, Value};

use super::{Budget, Ended, Keyed, Performed, Reading, Readout, repo_path};
use crate::change::Coverage;
use crate::exec::{Exec, Job};
use crate::host::{CheckCall, Function};
use crate::outcome::Skip;

/// Runs an engine function, given the tool its `with: {tool}` names.
pub(super) fn function(
    exec: &Exec<'_>,
    job: &Job<'_>,
    function: &BuiltinRef,
    with: &Map<String, Value>,
    budget: Budget<'_>,
) -> Performed {
    let tool = with.get("tool").and_then(Value::as_str).and_then(|t| ToolId::parse(t).ok());
    let run = |request: &ActionRequest, ports: &Ports<'_>| exec.engine.call(function.as_str(), request, ports);
    call(exec, job, Function::Engine { name: function.as_str(), tool: tool.as_ref(), run: &run }, with, budget)
}

/// Runs a pack extension.
pub(super) fn extension(
    exec: &Exec<'_>,
    job: &Job<'_>,
    code: &CodeRef<kind::Check>,
    with: &Map<String, Value>,
    budget: Budget<'_>,
) -> Performed {
    call(exec, job, Function::Extension(code), with, budget)
}

/// Calls `function` through the pack host.
fn call(
    exec: &Exec<'_>,
    job: &Job<'_>,
    function: Function<'_>,
    with: &Map<String, Value>,
    budget: Budget<'_>,
) -> Performed {
    let unit = &job.unit;
    let change = match exec.coverage {
        Coverage::Whole(_) => ReqCoverage::Whole,
        Coverage::Change(c) => ReqCoverage::Change(c.in_unit(&unit.dir)),
    };
    let files: Vec<String> = budget.files.iter().map(|f| unit.relative(f)).collect();
    let as_base = match (exec.in_place, &change) {
        (Some(empty), ReqCoverage::Change(change)) => Some(as_base(change, empty)),
        _ => None,
    };
    let new_dependencies = match (&function, &change) {
        (Function::Extension(_), ReqCoverage::Change(change)) if as_base.is_none() => {
            let mut new = new_dependencies(exec, &unit.dir, change);
            new.retain(|d| files.contains(&d.file));
            new
        }
        _ => Vec::new(),
    };
    let call = CheckCall {
        catalog: exec.catalog,
        tools: exec.tools,
        root: exec.root,
        env: exec.env,
        held: unit,
        settings: exec.settings,
        rule: RuleRef {
            id: job.rule.id.clone(),
            description: job.rule.description.clone(),
            severity: crate::exec::rule_severity(job.rule),
        },
        trigger: exec.trigger,
        files,
        change,
        as_base,
        new_dependencies,
        with,
        timeout: budget.timeout,
        tmp: exec.scratch_dir(&format!("{}/{:?}", job.rule.id, job.part), &unit.dir),
    };
    response(exec, job, exec.host.check(function, &call))
}

/// The change's files as the base had them, `empty` for one it did not have (08.71).
fn as_base(change: &Change, empty: &Path) -> Vec<AsBase> {
    let text = |file: &str| change.base_copy(file).unwrap_or_else(|| empty.to_path_buf());
    change.changed.iter().map(|file| AsBase { file: file.clone(), text: text(file) }).collect()
}

/// The packages the changed manifests of the unit at `dir` gained: read once for every extension called there.
fn new_dependencies(exec: &Exec<'_>, dir: &str, change: &Change) -> Vec<NewDependency> {
    let manifests = exec.engine.manifests();
    let changed: Vec<&str> = manifests.changed(change).collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let key = format!("{}\0{}\0{}", exec.moment(), change.base_copies.display(), changed.join("\0"));
    exec.shared.new_dependencies.get(key, || manifests.added(&exec.unit_dir(dir), &changed, change))
}

/// The response of a function or extension, as the run reads it (08.58–08.60).
fn response(exec: &Exec<'_>, job: &Job<'_>, r: ActionResponse) -> Performed {
    let notes = r.notes;
    let at = |p: &str| repo_path(exec, &job.unit.dir, p);
    let keyed = match r.attribution {
        Attribution::OnlyNew => {
            let keys = r.candidates.iter().map(|c| c.same.as_ref().map(|same| same.key.clone())).collect();
            Some(Keyed { keys, new_file_advice: false, base: BaseRun::OnTree })
        }
        Attribution::ByKey(base) => {
            let keys = r.candidates.iter().map(|c| base_key(exec, c, &at)).collect();
            Some(Keyed { keys, new_file_advice: false, base })
        }
        Attribution::ByFile | Attribution::SelfAttributed => None,
    };
    let ended = match r.outcome {
        Outcome::Skipped(why) => Ended::Skipped(Skip::ByAction(why)),
        Outcome::Unavailable(note) => Ended::Skipped(Skip::Unavailable(note)),
        Outcome::Failed(note) => Ended::Failed(note),
        Outcome::Ran => Ended::Read(Readout {
            findings: r
                .candidates
                .into_iter()
                .map(|c| {
                    let mut f = Finding::new(job.rule.id.clone(), c.severity, c.message);
                    f.unread = c.unread;
                    let f = match c.code {
                        Some(code) => f.with_code(code),
                        None => f,
                    };
                    match c.location {
                        ReqLocation::Line { file, line, column } => {
                            f.at(Location { path: at(&file), position: Some(Position { line, column }) })
                        }
                        ReqLocation::File { file } => f.at(Location::file(at(&file))),
                        ReqLocation::Files { files } => {
                            let mut paths = files.iter().map(|p| Location::file(at(p)));
                            match paths.next() {
                                Some(first) => paths.fold(f.at(first), Finding::also),
                                None => f,
                            }
                        }
                        ReqLocation::Nowhere => f,
                    }
                })
                .collect(),
            status: 0,
            output: String::new(),
            attribution: r.attribution,
            read: Reading::Decided,
            keyed,
            layer: LayerSays::default(),
            notes: Vec::new(),
            beside: Vec::new(),
        }),
    };
    Performed { ended, command: String::new(), notes }
}

/// What a run at the base is asked about `c` (08.71); `None`: it counts, or in that run is about a file the change
/// touched. One in a file the change created is compared with those of the files it deleted: code that moved.
fn base_key(exec: &Exec<'_>, c: &Candidate, at: &dyn Fn(&str) -> String) -> Option<String> {
    let change = exec.coverage.change()?;
    let same = c.same.as_ref()?;
    let file = match &c.location {
        ReqLocation::Line { file, .. } | ReqLocation::File { file } => at(file),
        ReqLocation::Files { .. } | ReqLocation::Nowhere => String::new(),
    };
    if change.created(&file) || change.deleted().any(|d| *d == file) {
        return change.deleted().next().map(|_| format!("moved\0{}", same.key));
    }
    let touched = change.is_changed(&file) || same.about.iter().any(|f| change.is_changed(&at(f)));
    (!touched).then(|| format!("{file}\0{}", same.key))
}

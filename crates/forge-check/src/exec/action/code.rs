//! Engine functions and pack extensions run as actions (08.56–08.61), called through the pack host; their response read
//! as the run reads it.

use forge_core::ids::ToolId;
use forge_core::output::{Finding, Location};
use forge_packs::model::code::{BuiltinRef, CodeRef, kind};
use forge_sdk::Ports;
use forge_sdk::action::{
    ActionRequest, ActionResponse, Attribution, Candidate, Coverage as ReqCoverage, Location as ReqLocation, Outcome,
    RuleRef,
};
use forge_tools::read::NoBase;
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
    let new_dependencies = match (&function, &change) {
        (Function::Extension(_), ReqCoverage::Change(change)) => {
            exec.engine.manifests().added(&exec.root.join(&unit.dir), &files, change)
        }
        _ => Vec::new(),
    };
    let name = format!("{}-{}", job.rule.id.as_str().replace('/', "-"), unit.dir.replace('/', "-"));
    let call = CheckCall {
        catalog: exec.catalog,
        tools: exec.tools,
        root: exec.root,
        held: &unit.held,
        rule: RuleRef {
            id: job.rule.id.clone(),
            description: job.rule.description.clone(),
            severity: crate::exec::rule_severity(job.rule),
        },
        trigger: exec.trigger,
        files,
        change,
        new_dependencies,
        with,
        timeout: budget.timeout,
        tmp: exec.scratch.join("calls").join(name),
    };
    response(exec, job, exec.host.check(function, &call))
}

/// The response of a function or extension, as the run reads it (08.58–08.60).
fn response(exec: &Exec<'_>, job: &Job<'_>, r: ActionResponse) -> Performed {
    let notes = r.notes;
    let at = |p: &str| repo_path(exec, job, p);
    let keyed = (r.attribution == Attribution::ByKey)
        .then(|| Keyed { keys: r.candidates.iter().map(|c| base_key(exec, c, &at)).collect(), no_base: NoBase::Keep });
    let ended = match r.outcome {
        Outcome::Skipped(why) => Ended::Skipped(Skip::ByAction(why)),
        Outcome::Unavailable(note) => Ended::Skipped(Skip::Unavailable(note)),
        Outcome::Ran => Ended::Read(Readout {
            findings: r
                .candidates
                .into_iter()
                .map(|c| {
                    let f = Finding::new(job.rule.id.clone(), c.severity, c.message);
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
            keyed,
        }),
    };
    Performed { ended, command: String::new(), notes }
}

/// What a run on the base's tree is asked about `c` (08.71); `None`: it counts, or in that run is about a file the change
/// touched. One in a file the change created is compared with those of the files it deleted: code that moved.
fn base_key(exec: &Exec<'_>, c: &Candidate, at: &dyn Fn(&str) -> String) -> Option<String> {
    let change = exec.coverage.change()?;
    let same = c.same.as_ref()?;
    let file = match &c.location {
        ReqLocation::Line { file, .. } | ReqLocation::File { file } => at(file),
        ReqLocation::Files { .. } | ReqLocation::Nowhere(_) => String::new(),
    };
    if change.created(&file) || change.deleted().any(|d| *d == file) {
        return change.deleted().next().map(|_| format!("moved\0{}", same.key));
    }
    let touched = change.is_changed(&file) || same.about.iter().any(|f| change.is_changed(&at(f)));
    (!touched).then(|| format!("{file}\0{}", same.key))
}

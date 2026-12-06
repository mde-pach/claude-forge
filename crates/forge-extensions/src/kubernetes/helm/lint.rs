//! `helm` (pack `kubernetes/helm`): for each Helm chart holding one of the run's files, `helm lint --strict`, then
//! its `helm template` output validated by kubeconform (strict, Kubernetes' schemas and the CRDs catalog's). A chart
//! whose dependencies are not built is a note. Findings are the chart's, not placed on lines.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Downloads, Location, Note, NoteKind, Nowhere};
use forge_sdk::tools::{RunDir, ToolAnswer, ToolCall, ToolFinding};
use forge_sdk::{Registry, kind};

use crate::support::text::dir_of;
use crate::support::{Answer, Call, ExtError, candidate, note, regex, respond};

/// The role of chart manifests (`Chart.yaml`): a chart is the directory holding one.
const CHARTS: &str = "helm-charts";

/// The tools.
const HELM: &str = "helm";
const KUBECONFORM: &str = "kubeconform";

/// Registers `helm`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("helm", |req, ports| respond(req, ports, check));
}

/// What a chart's checks gave.
#[derive(Default)]
struct Found {
    candidates: Vec<Candidate>,
    notes: Vec<Note>,
}

impl Found {
    fn finding(&mut self, call: &Call<'_>, message: String) {
        self.candidates.push(candidate(Location::Nowhere(Nowhere::Nowhere), message, call.severity()));
    }
}

fn check(call: &Call<'_>) -> Answer {
    let chart_dirs: Vec<&str> = call.role(CHARTS)?.iter().map(|c| dir_of(c)).collect();
    let charts: BTreeSet<&str> = call.files().iter().filter_map(|f| chart_of(&chart_dirs, f)).collect();
    let mut found = Found::default();
    for chart in charts {
        let label = if chart.is_empty() { "." } else { chart };
        lint(call, label, &mut found)?;
    }
    let mut response = ActionResponse::ran(found.candidates, Attribution::ByFile);
    for n in found.notes {
        response = response.with_note(n);
    }
    Ok(response)
}

/// The nearest chart directory at or above `file`'s directory.
fn chart_of<'c>(charts: &[&'c str], file: &str) -> Option<&'c str> {
    charts
        .iter()
        .filter(|c| c.is_empty() || file.starts_with(&format!("{c}/")))
        .max_by_key(|c| c.len())
        .copied()
}

/// `helm lint --strict`, then `helm template` and kubeconform, on one chart: the tool files' `lint`, `template`
/// and `validate` operations, run in the chart's directory.
fn lint(call: &Call<'_>, chart: &str, found: &mut Found) -> Result<(), ExtError> {
    let at = RunDir::Unit(chart.to_owned());
    // the reader skips a chart whose dependencies are not built, and prefixes each finding with the chart
    match call.ports.tools.call(call.req, &ToolCall::new(HELM, "lint").args(["."]).dir(at.clone()))? {
        ToolAnswer::Read(lines) if !lines.is_empty() => {
            for l in lines {
                found.finding(call, l.message);
            }
            return Ok(());
        }
        ToolAnswer::Read(_) => {}
        ToolAnswer::Skipped(n) => {
            found.notes.push(n);
            return Ok(());
        }
        ToolAnswer::Passed(_) => return Err(ExtError::NoReader { tool: HELM.to_owned(), op: "lint".to_owned() }),
    }
    let rendered = call.pass_tool(&ToolCall::new(HELM, "template").args(["."]).dir(at))?;
    if !rendered.exited_with(&[0]) {
        found.finding(call, format!("{chart}: helm template: {}", rendered.last_line()));
        return Ok(());
    }
    let work = call.req.tmp.join("helm");
    let cache = work.join("kubeconform-cache");
    std::fs::create_dir_all(&cache).map_err(|source| ExtError::Write { path: cache.clone(), source })?;
    let file = work.join(format!("{}.yaml", chart.replace('/', "_")));
    std::fs::write(&file, &rendered.stdout).map_err(|source| ExtError::Write { path: file.clone(), source })?;
    match call.req.downloads {
        Downloads::Allowed => {
            // `validate`: -cache <dir> then the file; its reader reads the documents that are not valid
            let validate = ToolCall::new(KUBECONFORM, "validate")
                .args([cache.display().to_string(), file.display().to_string()])
                .dir(RunDir::Own(work));
            for d in call.read_tool(&validate)? {
                resource(call, chart, &d, found);
            }
        }
        Downloads::Forbidden => found.notes.push(note(
            NoteKind::NotEnforced,
            format!("{chart}: helm template not validated: kubeconform downloads its schemas, and this run downloads nothing"),
        )),
    }
    Ok(())
}

/// What one of kubeconform's resources says.
fn resource(call: &Call<'_>, chart: &str, d: &ToolFinding, found: &mut Found) {
    let (kind, name, version) = (d.field("kind"), d.field("name"), d.field("version"));
    let msg = regex!(r"^problem validating schema\. Check JSON formatting: jsonschema validation failed with .* - ")
        .replace(d.field("message"), "")
        .into_owned();
    match d.field("result") {
        "statusInvalid" => found.finding(call, format!("{chart}: {kind} {name}: {msg}")),
        "statusError" if msg.starts_with("could not find schema") => {
            let group = version.rsplit_once('/').map_or("", |x| x.0);
            if group.is_empty() || !group.contains('.') || group.ends_with(".k8s.io") {
                found.finding(
                    call,
                    format!(
                        "{chart}: {kind} {name}: apiVersion {version} is not served by current Kubernetes (no schema); use its current apiVersion"
                    ),
                );
            } else {
                found.notes.push(note(NoteKind::NotEnforced, format!("{chart}: no schema for {kind} ({version})")));
            }
        }
        "statusError" if msg.starts_with("failed downloading schema") => found.notes.push(note(
            NoteKind::Machine,
            format!("{chart}: the schema for {kind} could not be downloaded (offline?)"),
        )),
        "statusError" => found.finding(call, format!("{chart}: {kind} {name}: {msg}")),
        _ => {}
    }
}

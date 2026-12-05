//! `helm` (pack `kubernetes/helm`): for each Helm chart holding one of the run's files, `helm lint --strict`, then
//! its `helm template` output validated by kubeconform (strict, Kubernetes' schemas and the CRDs catalog's). A chart
//! whose dependencies are not built is a note. Findings are the chart's, not placed on lines.

use std::collections::BTreeSet;
use std::path::Path;

use forge_sdk::action::{ActionResponse, Attribution, Candidate, Downloads, Location, Note, NoteKind, Nowhere};
use forge_sdk::{Registry, kind};
use serde_json::Value;

use crate::support::text::{dir_of, last_line, strip_ansi};
use crate::support::tools;
use crate::support::{Answer, Call, ExtError, candidate, note, regex, respond};

/// The role of chart manifests (`Chart.yaml`): a chart is the directory holding one.
const CHARTS: &str = "helm-charts";

/// The tools.
const HELM: &str = "helm";
const KUBECONFORM: &str = "kubeconform";

/// Where kubeconform finds the schemas of custom resources, after Kubernetes' own.
const CRDS_CATALOG: &str =
    "https://raw.githubusercontent.com/datreeio/CRDs-catalog/main/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json";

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

/// `helm lint --strict`, then `helm template` and kubeconform, on one chart.
fn lint(call: &Call<'_>, chart: &str, found: &mut Found) -> Result<(), ExtError> {
    let root = call.unit().root();
    let helm = tools::invocation(call.req, HELM)?;
    let ran = tools::run(call.ports, HELM, &helm.clone().args(["lint", "--strict", chart]).cwd(root))?;
    let out = ran.both();
    if out.contains("chart directory is missing these dependencies") {
        found.notes.push(note(
            NoteKind::Machine,
            format!("{chart}: its dependencies are not built (helm dependency build {chart})"),
        ));
        return Ok(());
    }
    if !ran.exited_with(&[0]) {
        let lines: Vec<&str> = out
            .lines()
            .filter(|l| regex!(r"^\[(ERROR|WARNING)\]|^Error").is_match(l))
            .filter(|l| !regex!(r"^Error: [0-9]+ chart\(s\) linted").is_match(l))
            .collect();
        if lines.is_empty() {
            return Err(ran.failed());
        }
        for l in lines {
            found.finding(call, format!("{chart}: helm lint: {l}"));
        }
        return Ok(());
    }
    let ran = tools::run(call.ports, HELM, &helm.args(["template", "forge", chart]).cwd(root))?;
    if !ran.exited_with(&[0]) {
        let err = strip_ansi(&ran.stderr);
        let first = err
            .lines()
            .find(|l| l.starts_with("Error"))
            .or_else(|| err.lines().find(|l| !l.trim().is_empty()))
            .unwrap_or("")
            .to_owned();
        found.finding(call, format!("{chart}: helm template: {first}"));
        return Ok(());
    }
    let work = call.req.tmp.join("helm");
    let cache = work.join("kubeconform-cache");
    std::fs::create_dir_all(&cache).map_err(|source| ExtError::Write { path: cache.clone(), source })?;
    let rendered = work.join(format!("{}.yaml", chart.replace('/', "_")));
    std::fs::write(&rendered, &ran.stdout).map_err(|source| ExtError::Write { path: rendered.clone(), source })?;
    match call.req.downloads {
        Downloads::Allowed => kubeconform(call, chart, &cache, &rendered, found),
        Downloads::Forbidden => {
            found.notes.push(note(
                NoteKind::NotEnforced,
                format!("{chart}: helm template not validated: kubeconform downloads its schemas, and this run downloads nothing"),
            ));
            Ok(())
        }
    }
}

/// kubeconform's validation of a rendered chart. A document whose apiVersion has no schema is a finding when its
/// group is one of Kubernetes' own (a removed apiVersion), else a note.
fn kubeconform(call: &Call<'_>, chart: &str, cache: &Path, file: &Path, found: &mut Found) -> Result<(), ExtError> {
    let inv = tools::invocation(call.req, KUBECONFORM)?
        .args(["-strict", "-output", "json", "-schema-location", "default", "-schema-location", CRDS_CATALOG, "-cache"])
        .arg(cache)
        .arg(file)
        .cwd(call.unit().root());
    let ran = tools::run(call.ports, KUBECONFORM, &inv)?;
    // invalid documents exit 1 with their JSON; an exit with no JSON could not validate
    let Some(json) = serde_json::from_str::<Value>(&ran.stdout).ok() else {
        if ran.exited_with(&[0]) {
            return Ok(());
        }
        return Err(ExtError::ToolFailed { tool: KUBECONFORM.to_owned(), why: last_line(&ran.stderr) });
    };
    for d in json.get("resources").and_then(Value::as_array).into_iter().flatten() {
        resource(call, chart, d, found);
    }
    Ok(())
}

/// What one of kubeconform's resources says.
fn resource(call: &Call<'_>, chart: &str, d: &Value, found: &mut Found) {
    let s = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let (kind, name, version) = (s("kind"), s("name"), s("version"));
    let msg = regex!(r"^problem validating schema\. Check JSON formatting: jsonschema validation failed with .* - ")
        .replace(&s("msg"), "")
        .into_owned();
    match s("status").as_str() {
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

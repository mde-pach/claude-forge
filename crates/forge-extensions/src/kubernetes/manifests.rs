//! `kube-manifests`: kube-linter's `lint`, with the checks `with` gives, on the Kubernetes manifests of the
//! directories of the run's own manifests: those and the objects next to them, which `dangling-service` and
//! `mismatching-selector` need. Which YAML is a manifest is read from its content, as the pack's `when` reads it (the
//! data `kubernetes`), outside a Helm chart's templates.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution};
use forge_sdk::files::EntryKind;
use forge_sdk::tools::ToolCall;
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{ancestors, dir_of, join};
use crate::support::{Answer, Call, ExtError, pattern};

/// The data the code reads.
pub(crate) const DATA: &str = "kubernetes";

/// `data/kubernetes.yaml`: what makes a YAML file a manifest, either one.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Data {
    /// A line giving a Kubernetes kind.
    kind: String,
    /// A line giving the API version of a Kubernetes group.
    api_version: String,
}

/// The tool.
const KUBE_LINTER: &str = "kube-linter";

/// The roles of Helm charts (`Chart.yaml`) and of their templates.
const CHARTS: &str = "helm-charts";
const TEMPLATES: &str = "helm-templates";

/// The action's `with`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct With {
    /// The operation: kube-linter's `lint`.
    op: Op,
    /// The kube-linter checks to run.
    checks: Vec<String>,
}

/// The operations of kube-linter this code runs.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Op {
    /// The tool file's `lint`.
    Lint,
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let with: With = call.with()?;
    let Op::Lint = with.op;
    let data: Data = call.data(DATA)?;
    let says = [
        pattern(&data.kind, "the data kubernetes's kind")?,
        pattern(&data.api_version, "the data kubernetes's api_version")?,
    ];
    let charts: Vec<&str> = call.role(CHARTS)?.iter().map(|c| dir_of(c)).collect();
    let mut dirs = BTreeSet::new();
    // a run's YAML file that is not there (deleted, or the base tree's run of a file the change adds) still names
    // its directory: the base comparison lints the same directories (08.43)
    for f in call.files() {
        let gone = (f.ends_with(".yaml") || f.ends_with(".yml")) && call.read(f)?.is_none();
        if gone || is_manifest(call, &says, &charts, f)? {
            dirs.insert(dir_of(f));
        }
    }
    let mut manifests = Vec::new();
    for d in dirs {
        for e in call.unit().entries(d)? {
            let Some(path) = join(d, &e.name) else { continue };
            if e.kind == EntryKind::File && is_manifest(call, &says, &charts, &path)? {
                manifests.push(path);
            }
        }
    }
    if manifests.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    // `lint`: its reader writes the config enabling exactly these checks (`{code}`) and keeps the findings in the
    // files it got
    let lint = ToolCall::new(KUBE_LINTER, "lint").codes(with.checks.iter().cloned()).files(manifests);
    let found = call.read_tool(&lint)?.into_iter().map(|f| call.tool_finding(f)).collect();
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// Whether `path` is a Kubernetes manifest: a `.yaml` / `.yml` with a line one of `says` takes, not a template of a
/// Helm chart.
fn is_manifest(call: &Call<'_>, says: &[Regex], charts: &[&str], path: &str) -> Result<bool, ExtError> {
    if !(path.ends_with(".yaml") || path.ends_with(".yml")) {
        return Ok(false);
    }
    if call.in_role(TEMPLATES, path)? && ancestors(dir_of(path)).any(|d| charts.contains(&d)) {
        return Ok(false);
    }
    let text = call.read(path)?.unwrap_or_default();
    Ok(text.lines().any(|l| says.iter().any(|s| s.is_match(l))))
}

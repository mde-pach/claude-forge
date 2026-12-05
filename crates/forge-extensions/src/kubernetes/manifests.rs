//! `kube-manifests`: kube-linter's `lint`, with the checks `with` gives, on the Kubernetes manifests of the
//! directories of the run's own manifests: those and the objects next to them, which `dangling-service` and
//! `mismatching-selector` need. Which YAML is a manifest is read from its content (a first document with top-level
//! `apiVersion` and `kind`), outside a Helm chart's templates.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution, Candidate};
use forge_sdk::files::EntryKind;
use forge_sdk::{Registry, kind};
use serde::Deserialize;

use crate::support::text::{dir_of, join};
use crate::support::tools::{self, Ran};
use crate::support::{Answer, Call, ExtError, regex, respond};

/// The tool.
const KUBE_LINTER: &str = "kube-linter";

/// The roles of Helm charts (`Chart.yaml`) and of their templates.
const CHARTS: &str = "helm-charts";
const TEMPLATES: &str = "helm-templates";

/// Registers `kube-manifests`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("kube-manifests", |req, ports| respond(req, ports, check));
}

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
    /// `lint --format plain --with-color=false --config <yaml> <files>`.
    Lint,
}

fn check(call: &Call<'_>) -> Answer {
    let with: With = call.with()?;
    let Op::Lint = with.op;
    let charts: Vec<&str> = call.role(CHARTS)?.iter().map(|c| dir_of(c)).collect();
    let mut dirs = BTreeSet::new();
    for f in call.files() {
        if is_manifest(call, &charts, f)? {
            dirs.insert(dir_of(f));
        }
    }
    let mut manifests = Vec::new();
    for d in dirs {
        for e in call.unit().entries(d)? {
            let path = join(d, &e.name);
            if e.kind == EntryKind::File && is_manifest(call, &charts, &path)? {
                manifests.push(path);
            }
        }
    }
    if manifests.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let config = call.req.tmp.join("kube-linter.yaml");
    let include: String = with.checks.iter().map(|c| format!("    - {c}\n")).collect();
    std::fs::write(&config, format!("checks:\n  doNotAutoAddDefaults: true\n  include:\n{include}"))
        .map_err(|source| ExtError::Write { path: config.clone(), source })?;
    let inv = tools::invocation(call.req, KUBE_LINTER)?
        .args(["lint", "--format", "plain", "--with-color=false", "--config"])
        .arg(&config)
        .args(&manifests)
        .cwd(call.unit().root());
    let ran = tools::run(call.ports, KUBE_LINTER, &inv)?;
    Ok(ActionResponse::ran(read(call, &ran)?, Attribution::ByFile))
}

/// The candidates of kube-linter's plain output: `path: (object: <obj>) message (check: code, …)`. Exit 1 is both
/// findings and every error: one without a finding could not lint.
fn read(call: &Call<'_>, ran: &Ran) -> Result<Vec<Candidate>, ExtError> {
    let mut out = Vec::new();
    for l in ran.both().lines() {
        let Some(c) = regex!(r"^(.*?): \(object: ([^)]*)\) (.*?) \(check: ([^,)]*)").captures(l) else { continue };
        let mut cand = call.at_file(&c[1], format!("{}: {} ({})", &c[4], &c[3], &c[2]));
        cand.code = Some(c[4].to_owned());
        out.push(cand);
    }
    if out.is_empty() && !ran.exited_with(&[0]) {
        return Err(ran.failed());
    }
    Ok(out)
}

/// Whether `path` is a Kubernetes manifest: a `.yaml` / `.yml` whose first document has top-level `apiVersion`
/// and `kind`, not a template of a Helm chart.
fn is_manifest(call: &Call<'_>, charts: &[&str], path: &str) -> Result<bool, ExtError> {
    if !(path.ends_with(".yaml") || path.ends_with(".yml")) {
        return Ok(false);
    }
    if call.in_role(TEMPLATES, path)? && charts.iter().any(|c| c.is_empty() || path.starts_with(&format!("{c}/"))) {
        return Ok(false);
    }
    let Some(text) = call.read(path)? else { return Ok(false) };
    let (mut body, mut api, mut kind) = (false, false, false);
    for l in text.lines() {
        if regex!(r"^(---|\.\.\.)(\s|$)").is_match(l) {
            if body {
                break;
            }
            continue;
        }
        if regex!(r"^\s*(#|$)").is_match(l) || l.starts_with('%') {
            continue;
        }
        body = true;
        api |= l.starts_with("apiVersion:");
        kind |= l.starts_with("kind:");
    }
    Ok(api && kind)
}

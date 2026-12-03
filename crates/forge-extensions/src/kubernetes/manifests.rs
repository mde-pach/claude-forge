//! Kubernetes: the manifests kube-linter reads.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use forge_core::Report;
use regex::Regex;

use crate::support::cx::{Cx, dir_of};

macro_rules! re {
    ($name:ident, $src:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($src).expect("regex"));
    };
}

// ---------------------------------------------------------------- kube-linter

/// `forge_kube_manifest`: a .yaml / .yml whose first document has top-level apiVersion and kind,
/// outside a Helm chart's templates/.
fn kube_manifest(cx: &Cx<'_>, p: &str) -> bool {
    re!(SEP, r"^(---|\.\.\.)(\s|$)");
    re!(SKIP, r"^\s*(#|$)");
    if !(p.ends_with(".yaml") || p.ends_with(".yml")) {
        return false;
    }
    // a chart's templates (the roles `helm-templates` below a `helm-charts` file's directory)
    if cx.role("helm-templates", p)
        && crate::support::cx::nearest_with_role(cx, "helm-charts", &dir_of(p)).is_some()
    {
        return false;
    }
    let Some(text) = cx.now(p) else {
        return false;
    };
    let (mut body, mut a, mut k) = (false, false, false);
    for l in text.lines() {
        if SEP.is_match(l) {
            if body {
                break;
            }
            continue;
        }
        if SKIP.is_match(l) || l.starts_with('%') {
            continue;
        }
        body = true;
        a |= l.starts_with("apiVersion:");
        k |= l.starts_with("kind:");
    }
    a && k
}

/// `forge_kube_manifests`: the Kubernetes manifests of the directories of the check's own
/// manifests (every one with --all), one per line, for `forge_do kube-linter lint` (§16.5): the
/// check's own and the objects next to them, which dangling-service and mismatching-selector
/// need. Which YAML is a manifest is read from its content, which no file role says yet.
pub fn kube_manifests(cx: &Cx<'_>, _args: &[String]) -> Report {
    let changed: Vec<String> = cx
        .change_files()
        .into_iter()
        .filter(|f| kube_manifest(cx, f))
        .collect();
    let dirs: BTreeSet<String> = changed.iter().map(|f| dir_of(f)).collect();
    if dirs.is_empty() {
        return Report::default();
    }
    Report {
        findings: cx
            .repo_files(&["*.yaml", "*.yml"])
            .into_iter()
            .filter(|f| dirs.contains(&dir_of(f)) && kube_manifest(cx, f))
            .map(|f| cx.error(f))
            .collect(),
        notes: vec![],
    }
}

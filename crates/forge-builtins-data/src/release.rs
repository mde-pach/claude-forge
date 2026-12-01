//! Releases (`release.sh`): release notes.

use std::collections::BTreeSet;

use forge_core::Report;

use crate::Run;
use crate::util::{dirname, join, re, toml_get};

/// How this project runs the changeset CLI: the runner of its package manager.
fn changeset_cmd(run: &Run<'_>) -> &'static str {
    if run.exists("bun.lock") || run.exists("bun.lockb") {
        "bunx changeset"
    } else if run.exists("pnpm-lock.yaml") {
        "pnpm changeset"
    } else if run.exists("yarn.lock") {
        "yarn changeset"
    } else {
        "npx changeset"
    }
}

/// `forge_release_notes <@role>`: Changesets (.changeset/config.json): a changed file of a
/// package whose package.json (the nearest one above it) is not "private": true, with no
/// .changeset/*.md added in the change. towncrier ([tool.towncrier] directory in towncrier.toml
/// or pyproject.toml): a changed .py file outside <@role> (tests) and that directory, with no
/// file added there.
pub fn release_notes(run: &Run<'_>, args: &[String]) -> Report {
    // compared with the base here: its findings are the change's as they are
    run.check.mark_attributed();
    let role = args.first().map(String::as_str).unwrap_or("@python-tests");
    let added: BTreeSet<String> = run.added().into_iter().collect();
    let mut r = Report::default();
    if run.exists(".changeset/config.json")
        && !added
            .iter()
            .any(|f| re(r"^\.changeset/[^/]+\.md$").is_match(f) && f != ".changeset/README.md")
    {
        let mut pkgs = BTreeSet::new();
        for f in run.changed() {
            if f.starts_with(".changeset/")
                || f.starts_with("node_modules/")
                || f.contains("/node_modules/")
            {
                continue;
            }
            let mut d = dirname(f);
            while d != "." && !run.exists(&join(&d, "package.json")) {
                d = dirname(&d);
            }
            let Some(pkg) = run.read(&join(&d, "package.json")) else {
                continue;
            };
            if re(r#""private"[ \t\r\n]*:[ \t\r\n]*true"#).is_match(&pkg) {
                continue;
            }
            pkgs.insert(d);
        }
        if !pkgs.is_empty() {
            r.findings.push(run.finding(format!(
                "The change touches published packages ({}) and adds no changeset; add one (.changeset/<name>.md, e.g. {}) describing it, or say why it needs no release note",
                pkgs.into_iter().collect::<Vec<_>>().join(", "),
                changeset_cmd(run)
            )));
        }
    }
    let mut dir = run
        .read("towncrier.toml")
        .and_then(|t| toml_get(&t, "tool.towncrier", "directory"))
        .unwrap_or_default();
    if dir.is_empty() {
        dir = run
            .read("pyproject.toml")
            .and_then(|t| toml_get(&t, "tool.towncrier", "directory"))
            .unwrap_or_default();
    }
    let dir = dir.trim_end_matches('/');
    let dir = dir.strip_prefix("./").unwrap_or(dir);
    if !dir.is_empty() {
        let prefix = format!("{dir}/");
        if added.iter().any(|f| f.starts_with(&prefix)) {
            return r;
        }
        if let Some(src) = run.changed().iter().find(|f| {
            !f.starts_with(&prefix) && f.ends_with(".py") && run.exists(f) && !run.role(role, f)
        }) {
            r.findings.push(run.finding(format!(
                "The change touches source code ({src}) and adds no news fragment; add one in {dir}/ (towncrier create), or say why it needs no release note"
            )));
        }
    }
    r
}

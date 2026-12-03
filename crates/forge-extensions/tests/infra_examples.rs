//! Every pack example of a rule whose check calls one of these builtins, or `forge_do` of a tool
//! whose adapter reads its findings (§16.5: hadolint, zizmor, actionlint, kube-linter, oasdiff,
//! terraform validate), holds when run through it, in a repository holding the example, with the
//! context the checker would give it (base copies, changed files, the check's files, accepted
//! changes). See tests/common for the tools (`FORGE_TEST_TOOLS`).

#[path = "infra_common/mod.rs"]
mod common;

use common::names;
use common::{Case, cases, ctx, expand, forge_do, gate, repo, tools};
use forge_core::Report;
use forge_extensions::Options;

/// The case's report, and the builtins it ran.
fn run(case: &Case, opts: &Options) -> (Report, Vec<String>) {
    let r = repo(case);
    let Some(files) = gate(case, &r, opts) else {
        return (Report::default(), vec![]);
    };
    let ctx = ctx(case, &r);
    let extra = common::check(Some(case.rule.clone()), files);
    let (args, mut ran) = expand(opts, &ctx, &extra, &case.args);
    let report = if case.builtin == "do" {
        forge_do(opts, &ctx, &extra, &args)
    } else {
        ran.push(case.builtin.clone());
        forge_extensions::run(opts, &case.builtin, &ctx, &extra, &args)
            .expect("a builtin of this crate")
    };
    (report, ran)
}

#[test]
fn pack_examples_hold() {
    let (opts, _dirs, mode) = tools();
    let all = cases();
    let mut failures = vec![];
    let mut used = std::collections::BTreeSet::new();
    for case in &all {
        let (report, builtins) = run(case, &opts);
        let ran = !builtins.is_empty() || case.builtin == "do";
        used.extend(builtins);
        let found = !report.findings.is_empty();
        let text = report.agent_text(200);
        for (_, term) in forge_core::internals::find(&text) {
            failures.push(format!("{}: agent text names {term}: {text}", case.name));
        }
        if text.contains("skipped") {
            failures.push(format!("{}: agent text says skipped: {text}", case.name));
        }
        let missing = report
            .notes
            .iter()
            .any(|n| n.kind == forge_core::NoteKind::MissingTool);
        if mode != "fake" && missing {
            eprintln!("{}: not checked here: {:?}", case.name, report.notes);
            continue;
        }
        if found != case.expect || (mode == "fake" && !report.notes.is_empty()) {
            failures.push(format!(
                "{}: expected {}, got (ran: {ran})\n{text}\nnotes: {:?}",
                case.name,
                if case.expect { "findings" } else { "none" },
                report.notes
            ));
        }
    }
    eprintln!(
        "{} pack examples of {} builtins, tools: {mode}",
        all.len(),
        used.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    // every builtin has pack examples (`forge_do` runs through its adapter's reader)
    let unused: Vec<&str> = names()
        .into_iter()
        .filter(|n| !used.iter().any(|u| u == n))
        .collect();
    assert!(
        unused.is_empty(),
        "builtins no pack example runs: {unused:?}"
    );
}

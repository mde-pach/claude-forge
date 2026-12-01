//! What the pack examples do not show: a Dockerfile hadolint cannot parse, missing tools, tools
//! that cannot run, --all; for the builtins and for the operations whose adapters read their
//! findings (§16.5).

mod common;

use std::collections::BTreeMap;

use common::{Case, check, ctx, fake_bin, forge_do, path_tools, repo};
use forge_builtins_infra::Options;
use forge_check::builtins::CheckCtx;
use forge_core::NoteKind;
use forge_core::builtin::Scope;

fn case(rule: &str, files: &[(&str, &str)]) -> Case {
    let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
    let rule = set
        .packs
        .values()
        .flat_map(|p| p.rules.iter())
        .find(|r| r.id == rule)
        .expect("rule")
        .clone();
    Case {
        name: rule.id.clone(),
        rule,
        builtin: String::new(),
        args: vec![],
        when_changed: None,
        head: BTreeMap::new(),
        files: files
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        expect: true,
    }
}

fn opts(bin: &std::path::Path) -> Options {
    path_tools(bin.to_string_lossy().into_owned())
}

#[test]
fn a_dockerfile_hadolint_cannot_parse_is_reported_once_per_run_at_its_line() {
    let bin = fake_bin();
    let o = opts(bin.path());
    let c = case(
        "docker/workdir",
        &[("Dockerfile", "FROM python:3.13-slim\nRUNN x\n")],
    );
    let r = repo(&c);
    let tmp = tempfile::tempdir().unwrap();
    let extra = || CheckCtx {
        tmp: Some(tmp.path().to_path_buf()),
        ..check(None, vec!["Dockerfile".into()])
    };
    let args = words(&["hadolint", "lint", "DL3045"]);
    let first = forge_do(&o, &ctx(&c, &r), &extra(), &args);
    assert_eq!(
        first.agent_text(10),
        "Dockerfile:2 this Dockerfile does not parse (column 4: missing whitespace); fix its syntax"
    );
    // the next rule of the same run: hadolint's output is reused, the error not repeated
    let second = forge_do(
        &o,
        &ctx(&c, &r),
        &extra(),
        &words(&["hadolint", "lint", "DL3006"]),
    );
    assert!(
        second.findings.is_empty() && second.notes.is_empty(),
        "{second:?}"
    );
}

#[test]
fn a_missing_tool_is_a_note_and_never_a_finding() {
    let empty = tempfile::tempdir().unwrap();
    let o = opts(empty.path());
    // (rule, the builtin or `forge_do` call, a file, its text)
    let calls: &[(&str, &[&str], &str, &str)] = &[
        (
            "docker/pin-base-image",
            &["do", "hadolint", "lint", "DL3006"],
            "Dockerfile",
            "FROM node\n",
        ),
        (
            "kubernetes/kube-linter",
            &[
                "do",
                "kube-linter",
                "lint",
                "latest-tag",
                "--",
                "deploy/a.yaml",
            ],
            "deploy/a.yaml",
            "apiVersion: v1\nkind: Service\n",
        ),
        (
            "terraform/tflint",
            &["tflint"],
            "main.tf",
            "variable \"x\" {}\n",
        ),
        (
            "terraform/validate",
            &["do", "terraform", "validate"],
            "main.tf",
            "variable \"x\" {}\n",
        ),
        (
            "github-actions/zizmor",
            &["do", "zizmor", "lint", "unpinned-uses"],
            ".github/workflows/a.yml",
            "on: push\n",
        ),
        (
            "github-actions/actionlint",
            &["do", "actionlint", "lint"],
            ".github/workflows/a.yml",
            "on: push\n",
        ),
        (
            "openapi/lint",
            &["do", "redocly", "lint", "openapi.yaml"],
            "openapi.yaml",
            "openapi: 3.1.0\n",
        ),
    ];
    for (rule, call, path, text) in calls {
        let c = case(rule, &[(path, text)]);
        let r = repo(&c);
        let extra = check(Some(c.rule.clone()), vec![path.to_string()]);
        let rep = if call[0] == "do" {
            forge_do(&o, &ctx(&c, &r), &extra, &words(&call[1..]))
        } else {
            forge_builtins_infra::run(&o, call[0], &ctx(&c, &r), &extra, &[]).unwrap()
        };
        assert!(rep.findings.is_empty(), "{call:?}: {:?}", rep.findings);
        assert!(
            rep.notes
                .iter()
                .any(|n| n.kind == NoteKind::MissingTool && n.rule.as_deref() == Some(*rule)),
            "{call:?}: {:?}",
            rep.notes
        );
    }
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_tool_that_cannot_run_is_a_note() {
    let bin = fake_bin();
    let o = opts(bin.path());
    let c = case(
        "kubernetes/kube-linter",
        &[(
            "deploy/a.yaml",
            "apiVersion: v1\nkind: Service\nmetadata:\n  name: a\n",
        )],
    );
    let r = repo(&c);
    let extra = check(None, vec!["deploy/a.yaml".into()]);
    let rep = forge_do(
        &o,
        &ctx(&c, &r),
        &extra,
        &words(&[
            "kube-linter",
            "lint",
            "no-such-check",
            "--",
            "deploy/a.yaml",
        ]),
    );
    assert!(rep.findings.is_empty());
    assert_eq!(rep.notes.len(), 1);
    assert_eq!(rep.notes[0].kind, NoteKind::ForgeFailure);
    assert!(
        rep.notes[0]
            .text
            .contains("check \"no-such-check\" not found"),
        "{:?}",
        rep.notes
    );
}

#[test]
fn comparisons_with_the_base_do_nothing_with_all() {
    let bin = fake_bin();
    let o = opts(bin.path());
    let c = case(
        "openapi/no-breaking",
        &[(
            "openapi.yaml",
            "openapi: 3.1.0\npaths:\n  /a:\n    get: {}\n",
        )],
    );
    let r = repo(&c);
    let mut all = ctx(&c, &r);
    all.scope = Scope::All;
    all.base = None;
    all.changed.clear();
    for b in ["trivy_config", "openapi_sync", "chart_version"] {
        let rep = forge_builtins_infra::run(&o, b, &all, &CheckCtx::default(), &[]).unwrap();
        assert!(
            rep.findings.is_empty() && rep.notes.is_empty(),
            "{b}: {rep:?}"
        );
    }
    let rep = forge_do(
        &o,
        &all,
        &CheckCtx::default(),
        &words(&["oasdiff", "diff", "openapi.yaml"]),
    );
    assert!(rep.findings.is_empty() && rep.notes.is_empty(), "{rep:?}");
}

/// trivy compares the directory with the base itself: its findings are marked as the change's,
/// so one in an unchanged file of the directory is not dropped.
#[test]
fn trivy_findings_are_marked_as_the_changes() {
    let bin = fake_bin();
    let o = opts(bin.path());
    let mut c = case(
        "terraform/misconfig",
        &[(
            "infra/network.tf",
            "resource \"aws_security_group\" \"web\" {\n  ingress {\n    from_port   = 22\n    cidr_blocks = [\"0.0.0.0/0\"]\n  }\n}\n",
        )],
    );
    c.head.insert(
        "infra/network.tf".into(),
        "resource \"aws_security_group\" \"web\" {\n}\n".into(),
    );
    let r = repo(&c);
    let tmp = tempfile::tempdir().unwrap();
    let attributed = tmp.path().join("attributed");
    let extra = CheckCtx {
        attributed: Some(attributed.clone()),
        tmp: Some(tmp.path().to_path_buf()),
        ..check(None, vec!["infra/network.tf".into()])
    };
    let rep = forge_builtins_infra::run(&o, "trivy_config", &ctx(&c, &r), &extra, &[]).unwrap();
    assert!(!rep.findings.is_empty(), "{rep:?}");
    assert!(attributed.exists());
}

/// In a change, a per-file tool checks the check's files only: when only a `when_changed` file
/// changed there is nothing of its own to check, not every workflow of the repository.
#[test]
fn a_change_with_no_files_of_its_own_checks_nothing() {
    let bin = fake_bin();
    let o = opts(bin.path());
    let mut c = case(
        "github-actions/zizmor-advice",
        &[(".github/actions/setup/install.sh", "npm ci\n")],
    );
    c.head.insert(
        ".github/workflows/lint.yml".into(),
        "name: lint\non: push\npermissions: {}\njobs:\n  lint:\n    runs-on: ubuntu-latest\n    permissions: {}\n    steps:\n      - run: npm install -g prettier\n".into(),
    );
    let r = repo(&c);
    let args = words(&["zizmor", "lint", "adhoc-packages"]);
    let rule = Some(c.rule.clone());
    let run = |files: Vec<String>| {
        let extra = check(rule.clone(), files);
        forge_do(&o, &ctx(&c, &r), &extra, &args)
    };
    let rep = run(vec![]);
    assert!(rep.findings.is_empty() && rep.notes.is_empty(), "{rep:?}");
    // the same workflow as a file of the change is checked
    let rep = run(vec![".github/workflows/lint.yml".into()]);
    assert!(!rep.findings.is_empty(), "{rep:?}");
}

//! §11 (audits of tool targets): the project's own tool run on the rule's examples, with stand-in
//! tools in the project's `.venv/bin` and `node_modules/.bin` that answer as the real ones do.

use std::path::Path;
use std::sync::Once;

use forge_check::probe::audit_target;
use forge_check::tools::LocalTools;
use forge_packs::model::{Rule, Target, ToolTarget};
use forge_render::report::{
    AuditResult, AuditStatus, Enforcement, enforcement_summary, format_audit, format_audits,
};
use serde_json::json;

/// The tool versions Forge learns are cached in its state: a directory of this test's.
fn home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let d = tempfile::tempdir().unwrap().keep();
        // SAFETY: set once, before any test of this file reads the environment.
        unsafe { std::env::set_var("FORGE_HOME", d) };
    });
}

fn tools() -> LocalTools {
    LocalTools {
        path: Some("/nonexistent".into()),
        ..Default::default()
    }
}

fn exe(dir: &Path, rel: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let f = dir.join(rel);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, script).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A project's ruff of `version`, with a config of its own, that reports `S307` for stdin
/// holding `eval(` (`always`: for anything).
fn ruff(dir: &Path, version: &str, always: bool) {
    std::fs::write(dir.join("ruff.toml"), "line-length = 100\n").unwrap();
    let test = if always { "true" } else { "grep -q 'eval('" };
    exe(
        dir,
        ".venv/bin/ruff",
        &format!(
            "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff {version}'; exit 0 ;; esac\ncase \" $* \" in *' --show-settings '*) printf 'linter.rules.enabled = [\\n\\tsuspicious-eval-usage (S307),\\n]\\n'; exit 0 ;; esac\nif {test}; then echo '[{{\"code\": \"S307\"}}]'; exit 1; fi\necho '[]'\n"
        ),
    );
}

fn rule(tool: &str, expects: &str, lang: &str, m: &str, n: &str) -> (Rule, ToolTarget) {
    let r: Rule = serde_json::from_value(json!({
        "id": "acme/r", "description": "A rule.",
        "scope": {"language": lang},
        "enforce": [{"target": "tool", "tool": tool, "expects": expects, "snippet": "the snippet"}],
        "examples": {"match": [m], "no_match": [n]},
    }))
    .unwrap();
    let Target::Tool(t) = r.enforce[0].clone() else {
        unreachable!()
    };
    (r, t)
}

fn audit(dir: &Path, r: &(Rule, ToolTarget)) -> AuditResult {
    audit_target(&tools(), dir, &r.0, &r.1, "")
}

#[test]
fn ruff_satisfied_unsatisfied_and_noisy() {
    home();
    let r = rule("ruff", "S307", "python", "eval(x)", "x = 1");
    let d = tempfile::tempdir().unwrap();
    ruff(d.path(), "0.6.9", false);
    let a = audit(d.path(), &r);
    assert_eq!(a.status, AuditStatus::Satisfied, "{a:?}");
    assert_eq!(format_audit(&a), "forge: acme/r ruff S307: satisfied");
    // a config that does not select the code: the config ruff runs with says so first
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("ruff.toml"), "line-length = 100\n").unwrap();
    exe(
        d.path(),
        ".venv/bin/ruff",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'ruff 0.6.9'; exit 0 ;; esac\necho '[]'\n",
    );
    let a = audit(d.path(), &r);
    assert_eq!(a.status, AuditStatus::Unsatisfied);
    assert_eq!(
        format_audit(&a),
        "forge: acme/r ruff S307: unsatisfied (not on at a level that blocks in the config ruff runs with here: the project's config switches it off, or does not include Forge's settings (forge apply says what to change))"
    );
    // reported for the no_match example too
    let d = tempfile::tempdir().unwrap();
    ruff(d.path(), "0.6.9", true);
    let a = audit(d.path(), &r);
    assert_eq!(a.status, AuditStatus::Unsatisfied);
    assert_eq!(
        a.detail.as_deref(),
        Some("S307 reported for a no_match example: x = 1")
    );
}

/// The installed release decides first: a code it does not have, or a release no range
/// covers, is `unavailable` (never a snippet).
#[test]
fn the_installed_release_decides_first() {
    home();
    let d = tempfile::tempdir().unwrap();
    ruff(d.path(), "0.15.0", false);
    let a = audit(
        d.path(),
        &rule("ruff", "AIR303", "python", "eval(x)", "x = 1"),
    );
    assert_eq!(a.status, AuditStatus::Unavailable);
    assert_eq!(
        a.detail.as_deref(),
        Some("AIR303 needs ruff ≥ 0.16.0; this project has 0.15.0")
    );
    assert!(a.snippet.is_none());
    let d = tempfile::tempdir().unwrap();
    ruff(d.path(), "0.1.0", false);
    let a = audit(
        d.path(),
        &rule("ruff", "S307", "python", "eval(x)", "x = 1"),
    );
    assert_eq!(a.status, AuditStatus::Unavailable);
    assert_eq!(
        a.detail.as_deref(),
        Some("no Forge adapter covers ruff 0.1.0 (Forge drives ruff 0.1.4 and later)")
    );
}

/// Biome's code history names a category by its group: a nursery rule newer than the project's
/// Biome is `unavailable`, never a snippet its config would reject.
#[test]
fn a_biome_rule_newer_than_the_release_is_unavailable() {
    home();
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("biome.json"), "{}\n").unwrap();
    exe(
        d.path(),
        "node_modules/.bin/biome",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Version: 2.0.6'; exit 0 ;; esac\nexit 0\n",
    );
    let a = audit(
        d.path(),
        &rule(
            "biome",
            "lint/nursery/noMisusedPromises",
            "typescript",
            "if (p()) {}",
            "x",
        ),
    );
    assert_eq!(a.status, AuditStatus::Unavailable, "{a:?}");
    assert_eq!(
        a.detail.as_deref(),
        Some("lint/nursery/noMisusedPromises needs biome ≥ 2.1.0; this project has 2.0.6")
    );
    assert!(a.snippet.is_none());
}

/// A configured tool that is not installed is skipped, never satisfied.
#[test]
fn a_tool_not_installed_is_skipped() {
    home();
    if std::env::var_os("VIRTUAL_ENV").is_some() {
        eprintln!("skipped: VIRTUAL_ENV is set (its ruff would be found)");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("ruff.toml"), "line-length = 100\n").unwrap();
    let a = audit(
        d.path(),
        &rule("ruff", "S307", "python", "eval(x)", "x = 1"),
    );
    assert_eq!(a.status, AuditStatus::Skipped);
    assert_eq!(
        a.detail.as_deref(),
        Some(
            "ruff is configured but not installed (node_modules/.bin, .venv/bin or the project's Python environment)"
        )
    );
    // without the project's config, Forge's pinned ruff would run: not in this cache
    std::fs::remove_file(d.path().join("ruff.toml")).unwrap();
    let a = audit(
        d.path(),
        &rule("ruff", "S307", "python", "eval(x)", "x = 1"),
    );
    assert_eq!(a.status, AuditStatus::Skipped);
    assert!(
        a.detail
            .as_deref()
            .is_some_and(|d| d
                .ends_with("(Forge runs its pinned ruff where the project does not configure it)")),
        "{:?}",
        a.detail
    );
}

/// A fixture of several files is written together, its paths kept under a directory of its own,
/// and the tool runs on all of them: an import cycle needs both modules on disk.
#[test]
fn a_fixture_of_several_files_runs_together() {
    home();
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("biome.json"),
        "{\"linter\": {\"rules\": {\"suspicious\": {\"noImportCycles\": \"error\"}}}}\n",
    )
    .unwrap();
    // reports the cycle when it is given both modules and each imports the other
    exe(
        d.path(),
        "node_modules/.bin/biome",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Version: 2.6.3'; exit 0 ;; esac\nshift\nn=0; c=0\nfor f; do case \"$f\" in *.ts) n=$((n+1)); grep -q 'from \"./' \"$f\" && c=$((c+1)) ;; esac; done\nif [ $n -eq 2 ] && [ $c -eq 2 ]; then echo '{\"diagnostics\": [{\"category\": \"lint/suspicious/noImportCycles\", \"severity\": \"error\"}]}'; else echo '{\"diagnostics\": []}'; fi\n",
    );
    let r: Rule = serde_json::from_value(json!({
        "id": "acme/r", "description": "A rule.",
        "scope": {"language": "typescript"},
        "enforce": [{"target": "tool", "tool": "biome", "expects": "lint/suspicious/noImportCycles", "snippet": "the snippet"}],
        "examples": {
            "match": [{"files": {"a.ts": "import { b } from \"./b\";\nexport const a = 1;\n", "b.ts": "import { a } from \"./a\";\nexport const b = a;\n"}}],
            "no_match": [{"files": {"a.ts": "export const a = 1;\n", "b.ts": "import { a } from \"./a\";\nexport const b = a;\n"}}],
        },
    }))
    .unwrap();
    let Target::Tool(t) = r.enforce[0].clone() else {
        unreachable!()
    };
    let a = audit(d.path(), &(r, t));
    assert_eq!(a.status, AuditStatus::Satisfied, "{a:?}");
    let left: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .filter(|n| n != "node_modules" && n != "biome.json")
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// A diagnostic at warning level does not enforce a rule: the checks do not block on warnings.
#[test]
fn a_warning_is_unsatisfied() {
    home();
    let d = tempfile::tempdir().unwrap();
    exe(
        d.path(),
        "node_modules/.bin/biome",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Version: 2.6.3'; exit 0 ;; esac\necho '{\"diagnostics\": [{\"category\": \"lint/suspicious/noExplicitAny\", \"severity\": \"warning\"}]}'\n",
    );
    // the config has it at error; the tool reports it as a warning all the same
    std::fs::write(
        d.path().join("biome.json"),
        "{\"linter\": {\"rules\": {\"suspicious\": {\"noExplicitAny\": \"error\"}}}}\n",
    )
    .unwrap();
    let r = rule(
        "biome",
        "lint/suspicious/noExplicitAny",
        "typescript",
        "let a: any",
        "let a: unknown",
    );
    let a = audit(d.path(), &r);
    assert_eq!(a.status, AuditStatus::Unsatisfied, "{a:?}");
    assert_eq!(
        a.detail.as_deref(),
        Some(
            "lint/suspicious/noExplicitAny is only a warning in your biome config, and Forge's checks do not block on warnings (e.g. let a: any)"
        )
    );
    // the example files were written inside the project and removed afterwards
    let left: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .filter(|n| n != "node_modules" && n != "biome.json")
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Audits print one line per rule, tool and outcome, the codes joined: the settings are in
/// Forge's file of the tool's (§11.1), so there is no config block to add.
#[test]
fn audits_print_one_line_per_rule() {
    let a = |rule: &str, expects: &str, detail: &str| AuditResult {
        rule: rule.into(),
        tool: "ruff".into(),
        expects: expects.into(),
        status: AuditStatus::Unsatisfied,
        dir: None,
        detail: Some(detail.into()),
        snippet: Some("[tool.ruff.lint] extend-select = [\"X\"]".into()),
    };
    let audits = [
        a("python/ruff", "S110", "off"),
        a("python/ruff", "S112", "off"),
        a("python/banned-api", "TID251", "off"),
        a("python/ruff", "S307", "S307 not reported for: x"),
    ];
    assert_eq!(
        format_audits(&audits),
        "forge: python/ruff ruff S110, S112: unsatisfied (off)
forge: python/banned-api ruff TID251: unsatisfied (off)
forge: python/ruff ruff S307: unsatisfied (S307 not reported for: x)"
    );
}

/// A rule without examples is audited by the config the tool runs with (§11.2): ty's level in
/// the project's ty config, Biome's through the files its config extends, the project's own
/// setting last.
#[test]
fn the_effective_config_decides_a_rule_without_examples() {
    home();
    let bin = tempfile::tempdir().unwrap();
    exe(
        bin.path(),
        "ty",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'ty 0.0.86'; exit 0 ;; esac\necho '[]'\n",
    );
    let tools = LocalTools {
        path: Some(bin.path().to_string_lossy().into_owned()),
        ..Default::default()
    };
    let tool_rule = |tool: &str, expects: &str| -> (Rule, ToolTarget) {
        let r: Rule = serde_json::from_value(json!({
            "id": "acme/r", "description": "A convention.",
            "scope": {"language": if tool == "ty" { "python" } else { "typescript" }},
            "enforce": [{"target": "tool", "tool": tool, "expects": expects, "snippet": "x"}],
        }))
        .unwrap();
        let Target::Tool(t) = r.enforce[0].clone() else {
            unreachable!()
        };
        (r, t)
    };
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("pyproject.toml"), "[project]\nname = \"x\"\n").unwrap();
    let (r, t) = tool_rule("ty", "redundant-cast");
    let st = |d: &Path| audit_target(&tools, d, &r, &t, "").status;
    assert_eq!(st(d.path()), AuditStatus::Unsatisfied);
    std::fs::write(
        d.path().join("ty.toml"),
        "[rules]\nredundant-cast = \"warn\"\n",
    )
    .unwrap();
    assert_eq!(st(d.path()), AuditStatus::Unsatisfied);
    std::fs::write(
        d.path().join("ty.toml"),
        "[rules]\nredundant-cast = \"error\"\n",
    )
    .unwrap();
    assert_eq!(st(d.path()), AuditStatus::Satisfied);

    // Biome: Forge's file, extended by the project's config, which may switch the rule off
    let d = tempfile::tempdir().unwrap();
    exe(
        d.path(),
        "node_modules/.bin/biome",
        "#!/bin/sh\ncase \"$1\" in --version) echo 'Version: 2.6.10'; exit 0 ;; esac\necho '{}'\n",
    );
    std::fs::write(
        d.path().join("package.json"),
        "{\"devDependencies\": {\"@biomejs/biome\": \"2.6.10\"}}",
    )
    .unwrap();
    std::fs::create_dir_all(d.path().join(".forge/tools")).unwrap();
    std::fs::write(
        d.path().join(".forge/tools/biome.settings.json"),
        "{\"linter\": {\"rules\": {\"style\": {\"useImportType\": \"error\"}, \"a11y\": \"error\"}}}",
    )
    .unwrap();
    let (r, t) = tool_rule("biome", "lint/style/useImportType");
    let config = |own: &str| {
        std::fs::write(
            d.path().join("biome.json"),
            format!("{{\"extends\": [\"./.forge/tools/biome.settings.json\"]{own}}}"),
        )
        .unwrap()
    };
    let st = || audit_target(&tools, d.path(), &r, &t, "");
    config("");
    assert_eq!(st().status, AuditStatus::Satisfied, "{:?}", st());
    config(", \"linter\": {\"rules\": {\"style\": {\"useImportType\": \"off\"}}}");
    assert_eq!(st().status, AuditStatus::Unsatisfied);
    // a group's own level covers its rules
    let (r2, t2) = tool_rule("biome", "lint/a11y/useAltText");
    assert_eq!(
        audit_target(&tools, d.path(), &r2, &t2, "").status,
        AuditStatus::Satisfied
    );
}

#[test]
fn enforcement_summary_counts_reasons() {
    let e = |id: &str, enforced: bool, why: &[&str]| Enforcement {
        id: id.into(),
        enforced,
        by: Vec::new(),
        not_enforced: why.iter().map(|s| s.to_string()).collect(),
    };
    let s = enforcement_summary(&[
        e("a/x", true, &[]),
        e("a/y", false, &["ruff codes not selected"]),
        e("a/z", false, &["ruff codes not selected"]),
        e("a/w", false, &["vitest not installed"]),
    ]);
    assert_eq!(
        s,
        "4 active, 1 enforced, 3 not enforced (2 ruff codes not selected, 1 vitest not installed)"
    );
}

//! 10 "Drift": 10.45–10.51.

use forge_tests::{Pack, Project, Value};

use super::*;

fn drift_json(p: &Project, args: &[&str]) -> Value {
    let run = p.forge(args.iter().copied().chain(["--json"]));
    run.json()["drift"].clone()
}

#[test]
fn s10_45_every_command_reports_the_same_drift() {
    let p = fresh();
    p.apply();
    let norms = norms_file(&p);
    p.file(&norms, "edited by hand\n");
    let diff = drift_json(&p, &["diff"]);
    assert_eq!(drift_json(&p, &["status"]), diff);
    assert!(diff.to_string().contains(&norms), "{diff}");
    assert!(p.forge(["apply", "--yes"]).output().contains(&norms));
    assert!(p.forge(["remove", "--dry-run"]).output().contains(&norms));
}

#[test]
fn s10_46_an_owned_file_with_another_hash_is_modified() {
    let p = fresh();
    p.apply();
    let norms = norms_file(&p);
    p.file(&norms, "edited by hand\n");
    let run = p.forge(["diff"]);
    run.exit(1);
    assert!(run.stdout.lines().any(|l| l.contains(&norms) && l.contains("modified")), "{}", run.stdout);
}

#[test]
fn s10_47_a_file_where_forge_would_create_one_is_not_forges() {
    // The norms file of the `acme` pack is an owned path the desired state claims (10 Formats, "Ownership").
    let p = fresh();
    p.file(".claude/rules/forge-acme.md", "mine\n").commit("mine");
    let run = p.forge(["diff"]);
    run.exit(1);
    let line = ".claude/rules/forge-acme.md: not forge's (forge would create it)";
    assert!(run.stdout.lines().any(|l| l.trim() == line), "{}", run.stdout);
}

#[test]
fn s10_48_entry_missing_and_entry_overridden() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", SANDBOX_ON));
    p.commit("init");
    p.apply();
    let mut s = settings(&p);
    s["permissions"]["ask"].as_array_mut().expect("ask").retain(|v| v != "Edit(forge.lock)");
    p.file(".claude/settings.json", &s.to_string());
    let mut local = json_at(&p, ".claude/settings.local.json");
    local["sandbox"][SANDBOX_KEY] = false.into();
    p.file(".claude/settings.local.json", &local.to_string());
    let out = p.forge(["diff"]).stdout;
    // 10.73: `<file>: <key> <value> is missing`; `<file>: <key> is <actual> (forge wrote <recorded>)`.
    let missing = ".claude/settings.json: permissions.ask \"Edit(forge.lock)\" is missing";
    assert!(out.lines().any(|l| l.trim() == missing), "{out}");
    let overridden = format!(".claude/settings.local.json: sandbox.{SANDBOX_KEY} is false (forge wrote true)");
    assert!(out.lines().any(|l| l.trim() == overridden), "{out}");
}

#[test]
fn s10_49_a_changed_or_unmarked_block_is_block_modified() {
    let p = fresh();
    p.file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG).commit("pre-commit");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    let text = p.read(".pre-commit-config.yaml");
    p.file(".pre-commit-config.yaml", &text.replace("claude-forge check --changed", "claude-forge check --all"));
    let out = p.forge(["diff"]).stdout;
    assert!(out.lines().any(|l| l.trim() == ".pre-commit-config.yaml: forge's block was modified"), "{out}");

    let unmarked = unmarked(&text);
    p.file(".pre-commit-config.yaml", &unmarked);
    let out = p.forge(["diff"]).stdout;
    let gone = ".pre-commit-config.yaml: forge's block markers are gone; remove its lines by hand";
    assert!(out.lines().any(|l| l.trim() == gone), "{out}");
}

#[test]
fn s10_50_include_missing_and_owned_keys_drift() {
    let p = Project::new();
    // the project configures ruff and ty: Forge includes its layer and writes its owned keys there (06.61)
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0\"\n\n[tool.ruff]\nline-length = 100\n\n[tool.ty]\n",
    );
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    p.commit("init");
    p.apply();
    let pyproject = p.read("pyproject.toml");
    p.file("pyproject.toml", &pyproject.replace("extend = \".forge/tools/ruff.toml\"\n", ""));
    let out = p.forge(["diff"]).stdout;
    let gone = "pyproject.toml: tool.ruff.extend is absent (forge wrote \".forge/tools/ruff.toml\")";
    assert!(out.lines().any(|l| l.trim() == gone), "{out}");
    // Without a terminal or --yes the include is not written back: 05.72's line; exit 1 (11, "a confirmation was
    // needed without a terminal").
    p.forge(["apply"]).exit(1).stderr_has("setup is incomplete; re-run with --yes");
    p.apply();
    p.assert_file_has("pyproject.toml", "extend = \".forge/tools/ruff.toml\"");

    // Owned keys: one includes entry per key; drift names the file, the key, its recorded and actual value.
    let includes = record_table(&p.path("forge.lock"), "includes");
    let owned = includes
        .iter()
        .find(|i| i.get("tool").map(String::as_str) == Some("ty") && key_path(i).is_some_and(|k| k.contains('.')))
        .unwrap_or_else(|| panic!("no owned key of ty recorded: {includes:?}"));
    let key = key_path(owned).expect("path");
    let file = owned.get("file").expect("file").clone();
    let leaf = key.rsplit('.').next().expect("leaf").trim_matches('"').to_string();
    let text = p.read(&file);
    p.file(
        &file,
        &text.lines().filter(|l| !l.trim_start().starts_with(&leaf)).map(|l| format!("{l}\n")).collect::<String>(),
    );
    let out = p.forge(["diff"]).stdout;
    assert!(out.lines().any(|l| l.contains(&file) && l.contains(&leaf) && l.contains("absent")), "{out}");

    // The project's own keys in that file are never drift.
    p.apply();
    let text = p.read("pyproject.toml");
    p.file("pyproject.toml", &text.replace("line-length = 100", "line-length = 120"));
    p.forge(["diff"]).success();
}

#[test]
fn s10_51_machine_artifacts_are_never_drift_on_another_clone() {
    let a = fresh();
    a.apply();
    a.commit("apply");
    let b = Project::new();
    b.git(["pull", "-q", &a.root().display().to_string(), "main"]);
    let drift = drift_json(&b, &["diff"]);
    assert_eq!(drift, serde_json::json!([]), "{drift}");
}

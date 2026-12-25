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
    p.file(NORMS, "edited by hand\n");
    let diff = drift_json(&p, &["diff"]);
    assert_eq!(drift_json(&p, &["status"]), diff);
    assert!(diff.to_string().contains(NORMS), "{diff}");
    assert!(p.forge(["apply", "--yes"]).output().contains(NORMS));
    assert!(p.forge(["remove", "--dry-run"]).output().contains(NORMS));
}

#[test]
fn s10_46_an_owned_file_with_another_hash_is_modified() {
    let p = fresh();
    p.apply();
    p.file(NORMS, "edited by hand\n");
    let run = p.forge(["diff"]);
    run.exit(1);
    assert!(run.stdout.lines().any(|l| l.contains(NORMS) && l.contains("modified")), "{}", run.stdout);
}

#[test]
fn s10_47_a_file_where_forge_would_create_one_is_not_forges() {
    // The norms file of the `acme` pack is an owned path the desired state claims (10 Formats, "Ownership").
    let p = fresh();
    p.file(NORMS, "mine\n").commit("mine");
    let run = p.forge(["diff"]);
    run.exit(1);
    assert!(run.stdout.lines().any(|l| l.contains(NORMS) && l.contains("not forge's")), "{}", run.stdout);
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
    let drift = drift_json(&p, &["diff"]);
    let lines: Vec<&str> = drift.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let [missing, overridden] = lines.as_slice() else { panic!("not two drifts: {drift}") };
    assert!(missing.contains("Edit(forge.lock)") && missing.contains("missing"), "{missing}");
    assert!(overridden.contains(SANDBOX_KEY) && overridden.contains("forge wrote"), "{overridden}");
}

#[test]
fn s10_49_a_changed_or_unmarked_block_is_block_modified() {
    let p = hooked();
    let text = p.read(".pre-commit-config.yaml");
    p.file(".pre-commit-config.yaml", &text.replace("claude-forge check --changed", "claude-forge check --all"));
    let out = p.forge(["diff"]).stdout;
    assert!(out.contains("block was modified"), "{out}");

    p.file(".pre-commit-config.yaml", &unmarked(&text));
    let out = p.forge(["diff"]).stdout;
    assert!(out.contains("block markers are gone"), "{out}");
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
    p.file("pyproject.toml", &pyproject.replace("extend = \"./.forge/tools/ruff.settings.toml\"\n", ""));
    let out = p.forge(["diff"]).stdout;
    assert!(out.contains("tool.ruff.extend is absent"), "{out}");
    // Without a terminal or --yes the include is not written back: 05.72's line; exit 1 (11, "a confirmation was
    // needed without a terminal").
    p.forge(["apply"]).exit(1).stderr_has("setup is incomplete; re-run with --yes");
    p.apply();
    p.assert_file_has("pyproject.toml", "extend = \"./.forge/tools/ruff.settings.toml\"");

    // Owned keys: one includes entry per key; drift names the file, the key, its recorded and actual value.
    let includes = record_table(&p.path("forge.lock"), "includes");
    let owned = includes
        .iter()
        .find(|i| text_of(i, "tool") == Some("ty") && key_path(i).is_some_and(|k| k.contains('.')))
        .unwrap_or_else(|| panic!("no owned key of ty recorded: {includes:?}"));
    let key = key_path(owned).expect("path");
    let file = text_of(owned, "file").expect("file").to_owned();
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

#[test]
fn s10_73_each_drift_is_one_line_in_the_words_of_its_kind() {
    let p = Project::new();
    p.pack(&normed().policy("sandbox", SANDBOX_ON)).pack(&Pack::new("beta").norm("Names are whole words."));
    let config = format!("{PYPROJECT}\n[tool.ruff]\nline-length = 100\n");
    p.file("pyproject.toml", &config).file("shop.py", "print(1)\n").file(".pre-commit-config.yaml", PRE_COMMIT_CONFIG);
    p.commit("init");
    p.forge(["apply", "--yes", "--pre-commit"]).success();
    let drift = || {
        let doc = drift_json(&p, &["diff"]);
        let mut lines: Vec<String> =
            doc.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        lines.sort();
        lines
    };
    assert!(drift().is_empty(), "{:#?}", drift());

    p.file(NORMS, "edited by hand\n").remove(".claude/rules/forge-beta.md");
    p.pack(&Pack::new("gamma").norm("Files are short.")).file(".claude/rules/forge-gamma.md", "mine\n");
    let shared = p.read(".claude/settings.json").replace("\"Edit(forge.lock)\"", "\"Edit(mine)\"");
    p.file(".claude/settings.json", &shared);
    let mut local = json_at(&p, ".claude/settings.local.json");
    local["sandbox"][SANDBOX_KEY] = false.into();
    p.file(".claude/settings.local.json", &local.to_string());
    let (block, include) = (p.read(".pre-commit-config.yaml"), p.read("pyproject.toml"));
    p.file(".pre-commit-config.yaml", &block.replace("check --changed", "check --all"));
    p.file("pyproject.toml", &include.replace("./.forge/tools/ruff.settings.toml", "mine.toml"));
    let mut want = vec![
        format!("{NORMS}: modified since forge wrote it"),
        ".claude/rules/forge-beta.md: missing".to_owned(),
        ".claude/rules/forge-gamma.md: not forge's (forge would create it)".to_owned(),
        ".claude/settings.json: permissions.ask \"Edit(forge.lock)\" is missing".to_owned(),
        format!(".claude/settings.local.json: sandbox.{SANDBOX_KEY} is false (forge wrote true)"),
        ".pre-commit-config.yaml: forge's block was modified".to_owned(),
        "pyproject.toml: tool.ruff.extend is \"mine.toml\" (forge wrote \"./.forge/tools/ruff.settings.toml\")"
            .to_owned(),
    ];
    want.sort();
    assert_eq!(drift(), want);

    p.file(".pre-commit-config.yaml", &unmarked(&block));
    p.file("pyproject.toml", &include.replace("extend = \"./.forge/tools/ruff.settings.toml\"\n", ""));
    let gone = drift();
    for line in [
        ".pre-commit-config.yaml: forge's block markers are gone; remove its lines by hand",
        "pyproject.toml: tool.ruff.extend is absent (forge wrote \"./.forge/tools/ruff.settings.toml\")",
    ] {
        assert!(gone.iter().any(|l| l == line), "no line {line:?} in {gone:#?}");
    }
}

//! 06.1–06.10 and 06.148: tool files, command models and formatters.

use forge_tests::{Pack, Project, json};

use super::support::*;

#[test]
fn s06_3_a_project_tool_replaces_the_bundled_one_and_status_lists_it() {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("actionlint", bundled_without_provision(ACTIONLINT)));

    let run = p.forge(["status"]);

    run.success().stdout_has("actionlint").stdout_has(".forge/packs/t/tools/actionlint.yaml");
}

#[test]
fn s06_5_b_a_replaced_pinned_tool_keeps_the_bundled_pin() {
    let p = actionlint_project();
    actionlint_exe();
    p.pack(&Pack::new("u").tool("actionlint", bundled_without_provision(ACTIONLINT)));

    let run = p.check_all();

    run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

#[test]
fn s06_6_a_tool_of_an_inactive_pack_is_known() {
    let p = Project::new();
    p.pack(
        // Not named `tools`: a pack named after a reserved directory is refused (02.35).
        &Pack::new("linters").when(json!({"files": ["never-here/**"]})).tool("gg", gg()),
    );
    p.pack(&Pack::new("t").rule("no-todo", run_rule("gg", "lint")));
    p.file("app.txt", "x\nTODO here\n");

    let run = p.check_all();

    run.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s06_7_a_tool_file_the_schema_refuses_stops_every_command() {
    let p = Project::new();
    let mut tool = gg();
    tool["operations"] = json!(5);
    p.pack(&Pack::new("t").tool("gg", tool));

    for args in [vec!["check", "--all"], vec!["status"]] {
        let run = p.forge(args);
        run.exit(2);
        let text = run.output();
        assert!(
            text.contains(".forge/packs/t/tools/gg.yaml") && text.contains("/operations"),
            "the message names the file and the field\n{run:?}"
        );
    }
}

#[test]
fn s06_8_a_a_project_command_model_replaces_the_bundled_one() {
    let p = Project::new();
    p.pack(
        &Pack::new("t").policy("no-rm", forge_tests::fixtures::no_rm_policy()).command("eval", json!({"does": "read"})),
    );
    p.apply();
    let s = p.session();

    let answer = s.pre_tool(&s.bash("eval rm -rf build"));

    answer.no_opinion();
}

#[test]
fn s06_8_b_a_project_command_model_adds_a_command() {
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .policy("no-rm", forge_tests::fixtures::no_rm_policy())
            .command("myeval", json!({"interprets": "argument"})),
    );
    p.apply();
    let s = p.session();

    let answer = s.pre_tool(&s.bash("myeval rm -rf build"));

    answer.denies("rm is not used here");
}

#[test]
fn s06_161_a_whole_run_reads_what_git_lists_never_what_it_ignores() {
    // build/ is ignored: mypy (by its flag) and flake8 (given the rule's files) report app.py and nothing under it
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n\
         [dependency-groups]\ndev = [\"mypy\", \"flake8\"]\n\n[tool.mypy]\n\n\
         [tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n",
    );
    let bad = "import os\n\nx: int = \"one\"\n";
    p.file(".gitignore", "build/\n").file("app.py", bad).file("build/gen.py", bad);
    p.uv(["lock", "--quiet"]).run().success();
    p.commit("init");
    p.apply();
    p.commit("apply");

    let report = p.check_all();
    for rule in ["python/mypy/typecheck", "python/flake8/lint"] {
        let paths = report.finding_paths(rule);
        assert!(paths.contains(&"app.py".to_owned()), "{rule} ran: {paths:?}\n{}", report.stdout);
        assert!(!paths.iter().any(|f| f.starts_with("build/")), "{rule} read build/: {paths:?}");
    }
}

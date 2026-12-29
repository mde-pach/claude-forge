//! 06.1–06.10 and 06.148: tool files, command models and formatters.

use forge_tests::{Pack, Project, json};
use rstest::rstest;

use super::support::*;

#[test]
fn s06_3_a_project_tool_replaces_the_bundled_one_and_status_lists_it() {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("actionlint", bundled_for_a_project(ACTIONLINT)));

    let run = p.forge(["status"]);

    run.success().stdout_has("actionlint").stdout_has(".forge/packs/t/tools/actionlint.yaml");
}

#[test]
fn s06_5_b_a_replaced_pinned_tool_keeps_the_bundled_pin() {
    let p = actionlint_project();
    pinned(ACTIONLINT);
    p.pack(&Pack::new("u").tool("actionlint", bundled_for_a_project(ACTIONLINT)));

    let run = p.check_all();

    run.exit(1).has_finding_at("t/workflows", ".github/workflows/ci.yml");
}

/// The bundled packs that take something of the replaced tool take what stays Forge's: its pin (`typescript`), how it
/// installs a package (`uv`), that its server is Forge's to give (`ty`), and the server it is (`serena`).
#[rstest]
fn s06_5_c_a_replaced_tool_other_bundled_tools_run_with_loads(
    #[values("typescript", "uv", "ty", "serena")] tool: &str,
) {
    let p = Project::new();
    p.pack(&Pack::new("t").tool(tool, bundled_for_a_project(tool)));

    p.forge(["pack", "validate"]).success();
}

#[test]
fn s06_5_d_a_replaced_mcp_server_keeps_what_forge_serves_and_guards() {
    let p = Project::new();
    p.file("pyproject.toml", PYPROJECT).file("app.py", "x = 1\n");
    p.pack(&Pack::new("t").tool("serena", bundled_for_a_project("serena")));

    p.commit_applied();

    p.assert_file_has(".mcp.json", "\"serena\"").assert_file_has(".serena/project.yml", "python_ty");
    let s = p.session();
    s.pre_tool(&s.call("mcp__serena__execute_shell_command", json!({"command": "ls"})))
        .denies("Run commands with Bash in this project.");
    s.pre_tool(&s.bash("git push --force")).denies("force");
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
    let p = ready(&[Pack::new("t").policy("no-rm", no_rm_policy()).command("eval", json!({"does": "read"}))]);
    let s = p.session();

    let answer = s.pre_tool(&s.bash("eval rm -rf build"));

    answer.no_opinion();
}

#[test]
fn s06_8_b_a_project_command_model_adds_a_command() {
    let p =
        ready(&[Pack::new("t").policy("no-rm", no_rm_policy()).command("myeval", json!({"operands": ["<shell>..."]}))]);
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
    p.commit_applied();

    let report = p.check_all();
    for rule in ["python/mypy/typecheck", "python/flake8/lint"] {
        let paths = report.finding_paths(rule);
        assert!(paths.contains(&"app.py".to_owned()), "{rule} ran: {paths:?}\n{}", report.stdout);
        assert!(!paths.iter().any(|f| f.starts_with("build/")), "{rule} read build/: {paths:?}");
    }
}

#[rstest]
#[case::pyproject("pyproject.toml", "[tool.mypy]\nfiles = [\"src\"]\n")]
#[case::its_own("mypy.ini", "[mypy]\nfiles = src\n")]
#[case::packages("setup.cfg", "[mypy]\nmypy_path = src\npackages = shop\n")]
fn s06_176_what_the_projects_configuration_says_to_check_is_what_is_checked(#[case] file: &str, #[case] config: &str) {
    // scripts/ has the wrong type too, and two modules of one name: `mypy .` stops on them
    let p = Project::new();
    let project = "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n\
                   [dependency-groups]\ndev = [\"mypy\"]\n\n\
                   [tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=0.9.17\"\n\n";
    let own = file == "pyproject.toml";
    p.file("pyproject.toml", &format!("{project}{}", if own { config } else { "" }));
    if !own {
        p.file(file, config);
    }
    let bad = "x: int = \"one\"\n";
    p.file("src/shop/__init__.py", "").file("src/shop/cart.py", bad);
    p.file("scripts/ci/github.py", bad).file("scripts/dev/github.py", bad);
    p.uv(["lock", "--quiet"]).run().success();
    p.commit_applied();

    let report = p.check_all();

    assert_eq!(report.finding_paths("python/mypy/typecheck"), ["src/shop/cart.py"], "{}", report.stdout);
}

#[rstest]
#[case::ruff("[tool.ruff]\nextend-exclude = [\"gen\"]\n", "x = {  \"a\":1 }\n")]
#[case::isort("[tool.isort]\nextend_skip = [\"gen\"]\n", "import sys\nimport os\n\nprint(os, sys)\n")]
fn s06_177_a_file_the_project_leaves_out_of_a_formatter_is_not_formatted_when_edited(
    #[case] config: &str,
    #[case] unformatted: &str,
) {
    let p = Project::new();
    p.file("pyproject.toml", &format!("[project]\nname = \"app\"\nversion = \"0\"\ndependencies = []\n\n{config}"));
    p.file("app.py", "x = 1\n").file("gen/api.py", "x = 1\n");
    p.commit_applied();
    let s = p.session().prompted("write them");

    s.write_through("app.py", unformatted);
    s.write_through("gen/api.py", unformatted);

    assert_ne!(p.read("app.py"), unformatted, "the formatter ran");
    p.assert_file_eq("gen/api.py", unformatted);
}

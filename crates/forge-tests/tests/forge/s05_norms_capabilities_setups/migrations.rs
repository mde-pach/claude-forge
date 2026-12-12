//! 05.107: a move to what Forge prefers is a norm where the project is on the old tool or release, and a guide the
//! agent prints with `claude-forge use`.

use forge_tests::gg::gg;
use forge_tests::{Pack, Project, Value, json};

const NORMS: &str = ".claude/rules/forge-t.md";

fn use_guide(p: &Project, name: &str) -> forge_tests::Run {
    p.forge_cmd().from_agent().args(["use", name]).run()
}

fn package_json(deps: &[(&str, &str)]) -> String {
    let deps: Vec<String> = deps.iter().map(|(n, v)| format!("\"{n}\": \"{v}\"")).collect();
    format!("{{\"name\": \"app\", \"devDependencies\": {{{}}}}}\n", deps.join(", "))
}

fn tool(package: &str) -> Value {
    let mut t = gg();
    t["packages"] = json!({"npm": package});
    t
}

#[test]
fn s05_107_a_a_tool_s_preferred_tool_is_named_where_the_project_uses_the_old_one() {
    let project = |deps: &[(&str, &str)]| {
        let p = Project::new();
        let mut old = tool("old-lint");
        old["preferred"] = json!({
            "tool": "gg",
            "guide": "Replace old's settings with gg's: old.width becomes gg.width.",
            "sources": ["https://example.org/gg/migrating-from-old"]
        });
        p.pack(&Pack::new("t").tool("old", old).tool("gg", tool("gg-lint")).norm("t holds."));
        p.file("package.json", &package_json(deps));
        p
    };

    let on_old = project(&[("old-lint", "1.0.0")]);
    on_old.apply();
    on_old.assert_file_has(NORMS, "This project uses old; Forge prefers gg.");
    on_old.assert_file_has(NORMS, "claude-forge use migrate-old-to-gg");
    use_guide(&on_old, "migrate-old-to-gg")
        .success()
        .stdout_has("old → gg")
        .stdout_has("old.width becomes gg.width")
        .stdout_has("- https://example.org/gg/migrating-from-old");

    let moved = project(&[("old-lint", "1.0.0"), ("gg-lint", "1.2.0")]);
    moved.apply();
    moved.assert_file_lacks(NORMS, "Forge prefers gg");
}

#[test]
fn s05_107_b_a_release_before_the_last_range_is_pointed_to_the_last_one() {
    let project = |version: &str| {
        let p = Project::new();
        let mut gg = tool("gg-lint");
        let ranges = gg["versions"]["ranges"].as_array_mut().expect("gg has ranges");
        let mut newer = ranges[0].clone();
        ranges[0]["to"] = json!("2.0.0");
        ranges[0]["migration"] = json!({
            "guide": "gg 2 reads gg.toml instead of .ggrc.",
            "sources": ["https://example.org/gg/2.0/upgrading"]
        });
        newer["from"] = json!("2.0.0");
        ranges.push(newer);
        p.pack(&Pack::new("t").tool("gg", gg).norm("t holds."));
        p.file("package.json", &package_json(&[("gg-lint", version)]));
        p
    };

    let old = project("1.5.0");
    old.apply();
    old.assert_file_has(NORMS, "This project uses gg 1.0.0 to before 2.0.0; Forge prefers gg 2.0.0.");
    use_guide(&old, "migrate-gg-1-0-0").success().stdout_has("gg 2 reads gg.toml instead of .ggrc.");

    let current = project("2.1.0");
    current.apply();
    current.assert_file_lacks(NORMS, "Forge prefers");
}

#[test]
fn s05_107_c_a_pack_s_migration_holds_where_its_condition_does() {
    let p = Project::new();
    let pack = Pack::new("t").norm("t holds.").field(
        "migrations",
        json!([{
            "name": "widgets-2",
            "from": "widgets 1",
            "to": "widgets 2",
            "when": {"dep": {"ecosystem": "npm", "name": "widgets", "version": "<2.0.0"}},
            "guide": "widgets 2 renames make() to build().",
            "sources": ["https://example.org/widgets/2"]
        }]),
    );
    p.pack(&pack);
    p.file("package.json", &package_json(&[("widgets", "1.4.0")]));

    p.apply();

    p.assert_file_has(NORMS, "This project uses widgets 1; Forge prefers widgets 2.");
    use_guide(&p, "migrate-widgets-2").success().stdout_has("widgets 2 renames make() to build().");
}

#[test]
fn s05_107_d_an_eslint_8_project_is_pointed_to_eslint_9_and_its_flat_config_rules_step_aside() {
    let p = Project::new();
    p.file("package.json", &package_json(&[("eslint", "8.57.0"), ("typescript", "5.6.3")]));
    p.file("tsconfig.json", "{}\n");
    p.file(".eslintrc.json", "{\"root\": true}\n");

    p.apply();

    let norms = ".claude/rules/forge-typescript-eslint.md";
    p.assert_file_has(norms, "This project uses eslint before 9.0.0; Forge prefers eslint 9.0.0.");
    p.assert_file_has(norms, "claude-forge use migrate-eslint-before-9");
    use_guide(&p, "migrate-eslint-before-9")
        .success()
        .stdout_has("@eslint/migrate-config")
        .stdout_has("- https://eslint.org/docs/latest/use/configure/migration-guide");
    // ESLint 9's own rules are outside eslint's span here (06.158): not among the active rules
    p.forge(["status"])
        .success()
        .stdout_has("typescript/eslint/ts-version (undecided)")
        .stdout_lacks("typescript/eslint/flat-config-only")
        .stdout_lacks("typescript/eslint/no-eslint-env");
}

#[test]
fn s05_107_e_a_mypy_project_type_checks_with_its_mypy_and_is_pointed_to_ty() {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependency-groups]\ndev = [\"mypy==1.11.2\"]\n\n[tool.mypy]\nstrict = true\n",
    );
    p.file("app.py", "x: int = 1\n");

    p.apply();

    p.forge(["status"]).success().stdout_has("replaced by python/mypy/typecheck");
    p.assert_file_has(".claude/rules/forge-python-mypy.md", "This project uses mypy; Forge prefers ty.");
    use_guide(&p, "migrate-mypy-to-ty")
        .success()
        .stdout_has("# ty: ignore[<rule>]")
        .stdout_has("- https://docs.astral.sh/ty/coming-from-mypy-or-pyright/");
}

#[test]
fn s05_107_f_a_prisma_release_candidate_of_the_next_major_gets_no_prisma_7_norm_and_prisma_6_gets_the_move() {
    // npm's `latest` for prisma is a Prisma 8 release candidate: a version range admits it unless capped (`<8.0.0-0`)
    let rc = Project::new();
    rc.file("package.json", &package_json(&[("prisma", "8.0.0-rc.43"), ("typescript", "5.9.2")]));
    rc.file("tsconfig.json", "{}\n");
    rc.file("prisma/schema.prisma", "datasource db {\n  provider = \"postgresql\"\n}\n");

    rc.apply();

    rc.assert_file_lacks(".claude/rules/forge-typescript-prisma.md", "Prisma 7. Generator");
    rc.assert_file_lacks(".claude/rules/forge-typescript-prisma.md", "migrate-prisma");

    let six = Project::new();
    six.file("package.json", &package_json(&[("prisma", "6.19.3"), ("typescript", "5.9.2")]));
    six.file("tsconfig.json", "{}\n");
    six.file("prisma/schema.prisma", "datasource db {\n  provider = \"postgresql\"\n}\n");

    six.apply();

    six.assert_file_has(
        ".claude/rules/forge-typescript-prisma.md",
        "This project uses Prisma 6; Forge prefers Prisma 7.",
    );
    use_guide(&six, "migrate-prisma-7").success().stdout_has("driver adapter").stdout_has("upgrading-to-prisma-7");
}

#[test]
fn s05_107_g_a_react_18_project_gets_the_version_neutral_react_items_and_the_upgrade_to_19() {
    let p = Project::new();
    p.file("package.json", &package_json(&[("react", "18.3.1"), ("react-dom", "18.3.1"), ("typescript", "5.9.2")]));
    p.file("tsconfig.json", "{}\n");

    p.apply();

    let norms = ".claude/rules/forge-typescript-react.md";
    p.assert_file_has(norms, "React Compiler's rules").assert_file_lacks(norms, "`forwardRef` is not needed");
    p.forge(["status"]).success().stdout_has("typescript/react/react-19-upgrade (on-demand)");
}

#[test]
fn s05_107_h_a_pip_tools_project_adds_dependencies_to_its_in_file_and_compiles() {
    let p = Project::new();
    p.file("requirements.in", "requests\n");
    p.file("requirements.txt", "# autogenerated by pip-compile\ncertifi==2025.1.31\nrequests==2.32.5\n");
    p.file("app.py", "import requests\n");

    p.apply();

    let norms = ".claude/rules/forge-python-pip.md";
    p.assert_file_has(norms, "a new dependency goes in the `.in` file, then `pip-compile")
        .assert_file_lacks(norms, "with the version to use");
}

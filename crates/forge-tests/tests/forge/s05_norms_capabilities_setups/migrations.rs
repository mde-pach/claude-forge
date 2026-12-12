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

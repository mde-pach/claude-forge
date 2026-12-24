//! 03.66–03.70: environments. A test ecosystem `acmeeco` whose manager `acmepm` is named by `acme.lock`; its tool is
//! `gg` (git), found in an environment's `bin` only (`source: [project]`), so a finding of `t/no-todo` says gg was
//! found there and the note `skipped: gg is not installed` says no environment holding it was. The manager asked is
//! `sh`, a real local program.

use std::fs;
use std::path::Path;

use forge_tests::files::copy_exe;
use forge_tests::gg::{gg, real_git, run_rule};
use forge_tests::report::assert_note_starts;
use forge_tests::{Pack, Project, Value, json};

const RULE: &str = "t/no-todo";

/// A project of `acmeeco` (its `acme.lock`), whose ecosystem finds its environment with `find`, and whose manager's
/// `environments` are `entries`; pack `t` runs gg from the project's environment on `app.txt`'s TODO.
fn acme(find: Value, entries: Value) -> Project {
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .ecosystem(json!({
                "ecosystems": {"acmeeco": {
                    "description": "Test packages.",
                    "manager": "acme.pm",
                    "environment": {"find": find, "bin": "bin", "base": {"as": "link"}}
                }},
                "facts": {"acme.pm": {"description": "The package manager.", "otherwise": "none"}},
                "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
                "environments": entries,
            }))
            .tool("gg", tool)
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("acme.lock", "").file("app.txt", "TODO\n");
    p
}

/// An environment at `dir` whose `bin` holds gg.
fn env_with_gg(dir: &Path) {
    copy_exe(&real_git(), &dir.join("bin/gg"));
}

#[test]
fn s03_66_a_the_managers_entry_finds_the_environment_where_its_when_holds() {
    let entry = json!([{"ecosystem": "acmeeco", "manager": "acmepm", "when": {"files": ["acme.cfg"]},
        "find": [{"dir": {"path": "managed-env"}}]}]);
    let p = acme(json!([{"dir": {"path": "acme-env"}}]), entry);
    env_with_gg(&p.path("managed-env"));
    fs::create_dir_all(p.path("acme-env/bin")).expect("test setup");

    let own = p.check_all();
    p.file("acme.cfg", "");
    let managed = p.check_all();

    own.no_finding(RULE);
    assert_note_starts(&own, "missing-tool", "skipped: gg is not installed");
    managed.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s03_66_b_an_entry_that_finds_nothing_falls_back_only_with_otherwise_default() {
    let entry = |otherwise: &str| {
        json!([{"ecosystem": "acmeeco", "manager": "acmepm", "otherwise": otherwise,
            "find": [{"ask": {"run": ["false"]}}]}])
    };
    let fallback = acme(json!([{"dir": {"path": "acme-env"}}]), entry("default"));
    env_with_gg(&fallback.path("acme-env"));
    let none = acme(json!([{"dir": {"path": "acme-env"}}]), entry("none"));
    env_with_gg(&none.path("acme-env"));

    let by_default = fallback.check_all();
    let by_none = none.check_all();

    by_default.exit(1).has_finding_at(RULE, "app.txt");
    by_none.no_finding(RULE);
    assert_note_starts(&by_none, "missing-tool", "skipped: gg is not installed");
}

#[test]
fn s03_67_a_var_way_finds_the_directory_its_variable_names() {
    let p = acme(json!([{"var": {"name": "ACME_ENV"}}]), json!([]));
    let outside = p.tmp().join("acme-env");
    env_with_gg(&outside);

    let unset = p.check_all();
    p.env("ACME_ENV", &outside.to_string_lossy());
    let set = p.check_all();

    unset.no_finding(RULE);
    set.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s03_68_an_ask_answer_is_kept_until_one_of_its_inputs_changes() {
    // the log is kept in .git, outside the tree Forge reads
    let p = acme(
        json!([]),
        json!([{"ecosystem": "acmeeco", "manager": "acmepm", "find": [{"ask": {
            "run": ["sh", "-c", "echo asked >> .git/asked.log; cat where.txt"],
            "inputs": {"files": ["where.txt"]}
        }}]}]),
    );
    let outside = p.tmp().join("asked-env");
    env_with_gg(&outside);
    p.file("where.txt", &format!("{}\n", outside.display()));
    let asked = || p.read(".git/asked.log").lines().count();

    p.check_all().exit(1).has_finding_at(RULE, "app.txt");
    p.check_all().exit(1);
    let kept = asked();
    p.file("where.txt", &format!("{}/\n", outside.display()));
    p.check_all().exit(1).has_finding_at(RULE, "app.txt");

    assert_eq!(kept, 1, "the second run asked again");
    assert_eq!(asked(), 2, "a changed input was not asked again");

    // the same size, written within the same second
    let moved = p.tmp().join("moved-env");
    env_with_gg(&moved);
    let write_at = |dir: &Path, nanos: u32| {
        p.file("where.txt", &format!("{}\n", dir.display()));
        let at = std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, nanos);
        fs::File::options().write(true).open(p.path("where.txt")).and_then(|f| f.set_modified(at)).expect("test setup");
    };
    write_at(&outside, 1_000_000);
    p.check_all().exit(1).has_finding_at(RULE, "app.txt");
    write_at(&moved, 2_000_000);
    p.check_all().exit(1).has_finding_at(RULE, "app.txt");
    assert_eq!(asked(), 4, "an edit within the second was not asked again");
}

#[test]
fn s03_68_d_without_a_home_directory_its_machine_inputs_are_no_files() {
    let p = acme(
        json!([]),
        json!([{"ecosystem": "acmeeco", "manager": "acmepm", "find": [{"ask": {
            "run": ["sh", "-c", "echo asked >> .git/asked.log; cat where.txt"],
            "inputs": {"machine": ["~/acmepm.toml"]}
        }}]}]),
    );
    let outside = p.tmp().join("asked-env");
    env_with_gg(&outside);
    p.file("where.txt", &format!("{}\n", outside.display()));
    let check = || {
        let forge = p.tmp().join("forge").to_string_lossy().into_owned();
        let claude = p.tmp().join("claude").to_string_lossy().into_owned();
        let cmd = p.forge_cmd().args(["check", "--all"]).env("FORGE_HOME", forge).env("CLAUDE_CONFIG_DIR", claude);
        cmd.env_remove("HOME").run()
    };

    check().exit(1).stdout_has(RULE);
    // not the home directory's: the project's own file of that name
    p.file("acmepm.toml", "");
    check().exit(1).stdout_has(RULE);

    assert_eq!(p.read(".git/asked.log").lines().count(), 1, "a file of the project was read as the home directory's");
}

#[test]
fn s03_69_a_file_is_no_environment() {
    // without a probe, a way that finds a file finds nothing, whatever its directory holds
    for find in
        [json!([{"dir": {"path": "acme-env/acme.cfg"}}]), json!([{"ask": {"run": ["echo", "acme-env/acme.cfg"]}}])]
    {
        let p = acme(find, json!([]));
        env_with_gg(&p.path("acme-env"));
        p.file("acme-env/acme.cfg", "");

        let run = p.check_all();

        run.no_finding(RULE);
        assert_note_starts(&run, "missing-tool", "skipped: gg is not installed");
    }
}

#[test]
fn s03_70_status_says_where_each_units_environment_is_and_what_found_it() {
    let p = acme(json!([{"dir": {"path": "acme-env"}}]), json!([]));
    env_with_gg(&p.path("acme-env"));

    let status = p.forge(["status"]);

    status.success().stdout_has(". (acmeeco): acme-env (found by ");
}

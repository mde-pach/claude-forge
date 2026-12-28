//! 03.66–03.70: environments. A test ecosystem `acmeeco` whose manager `acmepm` is named by `acme.lock`; its tool is
//! `gg` (git), found in an environment's `bin` only (`source: [project]`), so a finding of `t/no-todo` says gg was
//! found there and the note `skipped: gg is not installed` says no environment holding it was. The manager asked is
//! `sh`, a real local program.

use std::fs;
use std::path::Path;

use forge_tests::fixtures::RULE;
use forge_tests::gg::{acmeeco_project, env_with_gg, grep_rule};
use forge_tests::report::assert_note_starts;
use forge_tests::{Pack, Project, json};

#[test]
fn s03_66_a_the_manager_finds_the_environment_where_its_when_holds() {
    let managed = json!({"when": {"files": ["acme.cfg"]}, "find": [{"dir": "managed-env"}]});
    let p = acmeeco_project(json!([{"dir": "acme-env"}]), managed);
    env_with_gg(&p.path("managed-env"));
    fs::create_dir_all(p.path("acme-env/bin")).expect("test setup");

    let own = p.check_all();
    p.file("acme.cfg", "");
    let managed = p.check_all();

    own.no_finding(RULE);
    assert_note_starts(&own, "missing-tool", "skipped: gg is not installed");
    managed.exit(1).has_finding_at(RULE, "app.txt");
}

/// 03.74: what is installed is what the environment's files list, each read as a lock is.
#[test]
fn s03_74_the_files_of_an_environment_say_what_is_installed() {
    let through = |key: &str, capture: &str| json!({"key": key, "steps": [{"capture": capture}]});
    let read = json!({"key": ".", "fields": {
        "name": through("{path}", "^packages/([^/]+)/"), "version": through("made.version", "^v(.+)$"),
    }});
    let environment =
        json!({"find": [{"dir": "acme-env"}], "package_manifest": {"files": "packages/*/made.json", "read": read}});
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .ecosystem(json!({
                "ecosystems": {"acmeeco": {"manager": "acme.pm", "environment": environment}},
                "facts": {"acme.pm": "none"},
                "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
                "managers": {"acmepm": {"ecosystem": "acmeeco", "says": "This project uses acmepm."}},
            }))
            .rule("no-todo", {
                let mut rule = grep_rule("TODO");
                rule["when"] = json!({"installed": "acmeeco:left >=2"});
                rule
            }),
    );
    p.file("acme.lock", "").file("app.txt", "TODO\n");
    p.file("acme-env/packages/other/made.json", r#"{"made": {"version": "v9.0.0"}}"#);
    let installed = |version: &str| {
        p.file("acme-env/packages/left/made.json", &json!({"made": {"version": version}}).to_string());
        p.check_all()
    };

    installed("v1.5.0").no_finding(RULE);
    installed("v2.1.0").exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s03_66_b_a_manager_that_finds_nothing_falls_back_only_with_default() {
    let own = json!([{"dir": "acme-env"}]);
    let fallback = acmeeco_project(own.clone(), json!({"find": [{"run": ["false"]}, "default"]}));
    env_with_gg(&fallback.path("acme-env"));
    let none = acmeeco_project(own, json!({"find": [{"run": ["false"]}]}));
    env_with_gg(&none.path("acme-env"));

    let by_default = fallback.check_all();
    let by_none = none.check_all();

    by_default.exit(1).has_finding_at(RULE, "app.txt");
    by_none.no_finding(RULE);
    assert_note_starts(&by_none, "missing-tool", "skipped: gg is not installed");
}

#[test]
fn s03_67_a_var_way_finds_the_directory_its_variable_names() {
    let p = acmeeco_project(json!(["$ACME_ENV"]), json!(null));
    let outside = p.tmp().join("acme-env");
    env_with_gg(&outside);

    let unset = p.check_all();
    p.env("ACME_ENV", &outside.to_string_lossy());
    let set = p.check_all();

    unset.no_finding(RULE);
    set.exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s03_67_c_a_command_that_prints_several_lines_has_not_answered() {
    let own = json!([{"dir": "acme-env"}]);
    let two = json!({"find": [{"run": ["printf", "other-env\\nacme-env\\n"]}, "default"]});
    let p = acmeeco_project(own, two);
    fs::create_dir_all(p.path("other-env/bin")).expect("test setup");
    env_with_gg(&p.path("acme-env"));

    p.check_all().exit(1).has_finding_at(RULE, "app.txt");
}

#[test]
fn s03_68_a_commands_answer_is_kept_until_what_it_is_kept_by_changes() {
    // the log is kept in .git, outside the tree Forge reads
    let p = acmeeco_project(
        json!([]),
        json!({"find": [{
            "run": ["sh", "-c", "echo asked >> .git/asked.log; cat where.txt"],
            "kept_by": ["where.txt", "$ACME_HOME", "$ACMEPM_*"]
        }]}),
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

    // a variable it names, one with a prefix it names, and one it does not name
    p.env("ACME_HOME", "/acme").check_all().exit(1);
    assert_eq!(asked(), 5, "another ACME_HOME was not asked again");
    p.env("ACMEPM_CACHE", "/cache").check_all().exit(1);
    assert_eq!(asked(), 6, "a variable starting ACMEPM_ was not asked again");
    p.env("ACME_OTHER", "1").check_all().exit(1);
    assert_eq!(asked(), 6, "a variable it is not kept by asked again");
}

#[test]
fn s03_68_d_without_a_home_directory_the_files_of_the_machine_are_no_files() {
    let p = acmeeco_project(
        json!([]),
        json!({"find": [{
            "run": ["sh", "-c", "echo asked >> .git/asked.log; cat where.txt"],
            "kept_by": ["~/acmepm.toml"]
        }]}),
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
    for find in [json!([{"dir": "acme-env/acme.cfg"}]), json!([{"run": ["echo", "acme-env/acme.cfg"]}])] {
        let p = acmeeco_project(find, json!(null));
        env_with_gg(&p.path("acme-env"));
        p.file("acme-env/acme.cfg", "");

        let run = p.check_all();

        run.no_finding(RULE);
        assert_note_starts(&run, "missing-tool", "skipped: gg is not installed");
    }
}

#[test]
fn s03_70_status_says_where_each_units_environment_is_and_what_found_it() {
    let p = acmeeco_project(json!([{"dir": "acme-env"}]), json!(null));
    env_with_gg(&p.path("acme-env"));

    let status = p.forge(["status"]);

    status.success().stdout_has(". (acmeeco): acme-env (found by ");
}

#[test]
fn s03_67_h_a_folder_of_the_home_directory_is_found_there() {
    let p = acmeeco_project(json!([{"dir": "~/acme-envs/app"}]), json!(null));
    let home = p.tmp().join("home");
    env_with_gg(&home.join("acme-envs/app"));

    p.check_all().no_finding(RULE);
    p.env("HOME", &home.to_string_lossy());

    p.check_all().exit(1).has_finding_at(RULE, "app.txt");
}

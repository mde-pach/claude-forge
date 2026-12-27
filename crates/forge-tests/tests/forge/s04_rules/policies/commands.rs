//! Commands and how a command line is read (04.98–04.115, 04.133), through the hook: one line each. The reading itself
//! (every form of each behaviour) is tested in forge-guard's own tests (`crates/forge-guard/tests/guard.rs`), on
//! `Guard::judge`.

use forge_tests::files::write_exe;
use forge_tests::fixtures::{UV_PROJECT, decider_policy, deploy_guard, guard, ready};
use forge_tests::{LoadIssues, Pack, Project, json};

const DENIED: &str = "Production is deployed by the release pipeline";
const FETCH: &str = "Packages fetched on the fly need a yes.";

/// A committed project whose pack `acme` holds `pack`'s items and the deploy policy, applied.
fn deploy_project(pack: Pack) -> Project {
    ready(&[pack.policy("no-deploy", deploy_guard())])
}

/// A committed project holding an `ephemeral-exec` ask policy and `programs`, applied.
fn ephemeral_project(programs: &[&str]) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy("ephemeral", decider_policy(FETCH, "ask", "ephemeral-exec", "npx cowsay")));
    p.file("app.txt", "x\n");
    for f in programs {
        write_exe(&p.path(f), "#!/bin/sh\n");
    }
    p.commit("init");
    p.apply();
    p
}

#[test]
fn s04_98_the_guard_matches_parsed_simple_commands_never_raw_text() {
    let p = deploy_project(Pack::new("acme"));
    let s = p.session();
    s.pre_tool(&s.bash("echo \"deploy prod\"")).not_refused();
}

#[test]
fn s01_10_a_word_in_a_comment_a_message_or_a_heredoc_triggers_no_guard() {
    let p = deploy_project(Pack::new("acme"));
    let s = p.session();
    let prose = [
        "echo done # then deploy prod",
        "# deploy prod\necho done",
        "git commit -m 'deploy prod'",
        "cat <<'EOF' > notes.txt\ndeploy prod\nEOF",
    ];
    for line in prose {
        s.pre_tool(&s.bash(line)).not_refused();
    }
    s.pre_tool(&s.bash("echo done # first\ndeploy prod")).denies(DENIED);
}

#[test]
fn s04_99_the_guard_follows_what_runs() {
    let p = deploy_project(Pack::new("acme"));
    let s = p.session();
    s.pre_tool(&s.bash("echo app | xargs deploy prod")).denies(DENIED);
}

#[test]
fn s04_100_command_positions_follow_the_command_models() {
    let p = ready(&[Pack::new("acme").policy(
        "no-reset",
        guard("Resetting the database loses its data.", "deny", "prisma migrate reset", "prisma migrate reset"),
    )]);
    let s = p.session();
    s.pre_tool(&s.bash("sudo -u bob nice -n 5 npx prisma migrate reset"))
        .denies("Resetting the database loses its data.");
}

#[test]
fn s04_101_cd_moves_the_directory_of_later_commands() {
    let p = ephemeral_project(&["web/node_modules/.bin/cowsay"]);
    let s = p.session();
    s.pre_tool(&s.bash("cd web && npx cowsay hi")).not_refused();
    // 04.112: a file that cannot be run is no installed program
    p.file("web/node_modules/.bin/figlet", "");
    s.pre_tool(&s.bash("cd web && npx figlet hi")).asks(FETCH);
}

/// A project whose policy `acme/manager` keeps installs to its package manager. The fact comes from the project's
/// files: uv.lock makes uv the manager.
fn uv_manager_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "manager",
        json!({
            "description": "Packages go in through the project's package manager.",
            "deny": {"run": "forge/package-manager", "with": {"fact": "python.pm"}},
            "tests": {"match": ["pip install requests"], "no_match": ["true"]},
        }),
    ));
    UV_PROJECT.iter().fold(&p, |p, (path, text)| p.file(path, text)).commit("init");
    p.apply();
    p
}

#[test]
fn s04_101_b_a_pushd_without_a_directory_goes_back_to_one_it_kept() {
    let p = uv_manager_project();
    let s = p.session();
    // Outside the repository, only the question on a named package is left
    s.pre_tool(&s.bash("pushd /usr && pip install requests")).asks("it adds requests");
    s.pre_tool(&s.bash("pushd /usr && pushd && pip install requests")).denies("uv");
    s.pre_tool(&s.bash("pushd /usr && pushd +1 && pip install requests")).denies("uv");
}

#[test]
fn s04_102_each_simple_command_is_read_through_its_model_else_the_shell_grammar() {
    let p =
        ready(
            &[Pack::new("acme").policy("no-push", guard("Pushes are the person's.", "deny", "git push", "git push"))],
        );
    let s = p.session();
    // git's model: `-c` takes a value, so `push` is the subcommand.
    s.pre_tool(&s.bash("git -c core.pager=cat push origin")).denies("Pushes are the person's.");
}

#[test]
fn s04_103_the_longest_sub_selects_and_versioned_names_match() {
    let p = deploy_project(Pack::new("acme").command(
        "shipit",
        json!({"subcommands": [{"names": ["exec"], "does": "read"}, {"names": ["exec run"], "does": "run"}]}),
    ));
    let s = p.session();
    s.pre_tool(&s.bash("shipit exec run deploy prod")).denies(DENIED);
}

#[test]
fn s04_104_value_options_take_the_next_word() {
    let p = ready(&[Pack::new("acme")
        .command("shipit", json!({"options": {"<value>": ["--target", "-t"], "no-op": ["--dry-run", "-n"]}}))
        .policy("no-launch", guard("Launches are the pipeline's.", "deny", "shipit launch", "shipit launch"))]);
    let s = p.session();
    s.pre_tool(&s.bash("shipit --target prod launch")).denies("Launches are the pipeline's.");
}

#[test]
fn s04_105_run_makes_a_command_position_and_exec_fetches_unless_installed() {
    let p = ephemeral_project(&[]);
    let s = p.session();
    s.pre_tool(&s.bash("npm exec cowsay")).asks(FETCH);
}

#[test]
fn s04_106_scripts_stdin_and_arguments_a_command_interprets_are_parsed() {
    let p = deploy_project(Pack::new("acme"));
    let s = p.session();
    s.pre_tool(&s.bash("bash <<'EOF'\ndeploy prod\nEOF")).denies(DENIED);
}

#[test]
fn s04_107_an_interpreter_given_no_program_reads_it_from_stdin() {
    let p = ready(&[Pack::new("acme").policy(
        "no-pipe",
        guard("Downloaded scripts are not run.", "deny", "curl | {sh,python*}", "curl https://example.com/x | sh"),
    )]);
    let s = p.session();
    s.pre_tool(&s.bash("curl -s https://example.com/x | python3")).denies("Downloaded scripts are not run.");
}

#[test]
fn s04_108_a_line_with_a_syntax_error_is_still_judged() {
    let p = deploy_project(Pack::new("acme"));
    let s = p.session();
    s.pre_tool(&s.bash("deploy prod; if then (")).denies(DENIED);
}

#[test]
fn s04_109_a_decider_given_commands_decides_those_only() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "npm-only",
        json!({
            "description": "npm's fetched packages need a yes.",
            "ask": {"run": "forge/ephemeral-exec", "commands": "npm"},
            "tests": {"match": ["npm exec cowsay"], "no_match": ["true"]},
        }),
    ));
    // the bundled safety pack guards npx too
    p.forge_yaml(json!({"packs": {"remove": ["safety"]}}));
    p.commit_applied();
    let s = p.session();
    s.pre_tool(&s.bash("npx cowsay")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "neither",
        json!({
            "description": "Nothing to match.",
            "deny": {},
            "tests": {"match": ["ls"], "no_match": ["true"]},
        }),
    ));
    p.assert_refused_at("acme/policies/neither.yaml", "/deny");
}

#[test]
fn s04_110_a_star_holds_for_any_command() {
    let p = Project::new();
    let mut any = guard("No commands at all here.", "deny", "*", "ls");
    // it holds for every command: no case it does not match
    any["tests"] = json!({"match": ["ls"]});
    p.pack(&Pack::new("acme").policy("any", any));
    p.file("app.txt", "x\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.bash("ls")).denies("No commands at all here.");
}

#[test]
fn s04_110_b_a_dot_does_not_match_a_newline_unless_the_expression_says_so() {
    let p = Project::new();
    let named = |re: &str| json!({"command": "note", "word": re});
    p.pack(
        &Pack::new("acme")
            .policy("one-line", guard("On one line.", "deny", named("alpha.*beta"), "note 'alpha beta'"))
            .policy("any-line", guard("On any line.", "deny", named("(?s)gamma.*delta"), "note 'gamma delta'")),
    );
    p.file("app.txt", "x\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.bash("note 'alpha beta'")).denies("On one line.");
    s.pre_tool(&s.bash("note 'alpha\nbeta'")).no_opinion();
    s.pre_tool(&s.bash("note 'gamma\ndelta'")).denies("On any line.");
}

#[test]
fn s04_112_ephemeral_exec_finds_launchers_that_would_fetch() {
    let p = ephemeral_project(&["node_modules/.bin/cowsay"]);
    let s = p.session();
    s.pre_tool(&s.bash("npx cowsay@1.6.0 hi")).asks(FETCH);
}

#[test]
fn s04_113_package_add_finds_installs_naming_a_package() {
    let p = ready(&[Pack::new("acme").policy(
        "adds",
        decider_policy("Adding a package needs a yes.", "ask", "package-add", "pip install requests"),
    )]);
    let s = p.session();
    s.pre_tool(&s.bash("pip install requests")).asks("Adding a package needs a yes.");
}

const DJANGO_MANIFEST: &str = "[project]\nname = \"shop\"\nversion = \"0\"\ndependencies = [\"django>=5\"]\n";

/// A project of [`DJANGO_MANIFEST`] whose policy `acme/adds` asks before a package is added.
fn package_add_project() -> Project {
    let p = Project::new();
    p.pack(
        &Pack::new("acme").policy(
            "adds",
            decider_policy("Adding a package needs a yes.", "ask", "package-add", "pip install requests"),
        ),
    );
    p.file("pyproject.toml", DJANGO_MANIFEST).commit("init");
    p.apply();
    p
}

#[test]
fn s04_113_b_an_edit_adding_a_package_to_a_manifest_asks_naming_it() {
    let p = package_add_project();
    let s = p.session();

    let added = DJANGO_MANIFEST.replace("[\"django>=5\"]", "[\"django>=5\", \"django-stubs>=5\"]");
    s.pre_tool(&s.write("pyproject.toml", &added)).asks("Adding a package needs a yes.").asks("django-stubs");
    s.pre_tool(&s.edit("pyproject.toml", "\"django>=5\"", "\"django>=5\", \"httpx\"")).asks("httpx");
    // A version bump or another key adds nothing
    s.pre_tool(&s.edit("pyproject.toml", "django>=5", "django>=5.1")).not_refused();
    s.pre_tool(&s.edit("pyproject.toml", "version = \"0\"", "version = \"1\"")).not_refused();
}

#[test]
fn s04_113_c_a_servers_edit_adding_a_package_to_a_manifest_asks_too() {
    let p = package_add_project();
    let s = p.session();
    let adds = json!({
        "relative_path": "pyproject.toml", "needle": "[\"django>=5\"]", "repl": "[\"django>=5\", \"httpx\"]", "mode": "literal",
    });
    s.pre_tool(&s.call("mcp__serena__replace_content", adds)).asks("Adding a package needs a yes.").asks("httpx");
}

#[rstest::rstest]
#[case::go("go.mod", "module example.com/app\n\ngo 1.24\n\nrequire example.com/left v1.2.3\n", ("require example.com/left v1.2.3", "require example.com/left v1.2.3\nrequire example.com/right v1.0.0"), "example.com/right")]
#[case::cargo("Cargo.toml", "[package]\nname = \"app\"\n\n[dependencies]\nleft = \"1.2\"\n", ("left = \"1.2\"", "left = \"1.2\"\nright = \"1\""), "right")]
#[case::pip_below_the_unit("docs/requirements.txt", "left==1.2\n", ("left==1.2", "left==1.2\nright==1.0"), "right")]
#[case::ruby("Gemfile", "source \"https://rubygems.org\"\n\ngem \"left\", \"~> 1.2\"\n", ("gem \"left\", \"~> 1.2\"", "gem \"left\", \"~> 1.2\"\ngem \"right\""), "right")]
#[case::php("composer.json", "{\"require\": {\"php\": \">=8.2\", \"acme/left\": \"^1.2\"}}\n", ("\"acme/left\": \"^1.2\"", "\"acme/left\": \"^1.2\", \"acme/right\": \"^1.0\""), "acme/right")]
fn s04_113_d_an_edit_of_any_ecosystem_s_manifest_that_adds_a_package_asks(
    #[case] manifest: &str,
    #[case] text: &str,
    #[case] (old, new): (&str, &str),
    #[case] added: &str,
) {
    let p = package_add_project();
    p.file(manifest, text).commit("a manifest");
    let s = p.session();
    s.pre_tool(&s.edit(manifest, old, new)).asks("Adding a package needs a yes.").asks(added);
    s.pre_tool(&s.edit(manifest, "1.2", "1.4")).not_refused();
}

#[test]
fn s04_114_package_manager_finds_packages_put_in_around_the_manager() {
    let p = uv_manager_project();
    let s = p.session();
    s.pre_tool(&s.bash("pip install requests")).denies("uv");

    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "no-fact",
                json!({
                    "description": "Packages go in through the manager.",
                    "deny": {"run": "forge/package-manager"},
                    "tests": {"match": ["pip install requests"], "no_match": ["true"]},
                }),
            )
            .policy(
                "stray-fact",
                json!({
                    "description": "Adding a package needs a yes.",
                    "ask": {"run": "forge/package-add", "with": {"fact": "python.pm"}},
                    "tests": {"match": ["pip install requests"], "no_match": ["true"]},
                }),
            ),
    );
    p.assert_refused_at("acme/policies/no-fact.yaml", "/deny");
    p.assert_refused_at("acme/policies/stray-fact.yaml", "/ask/with");
}

#[test]
fn s04_115_pre_turn_changes_finds_discards_of_the_persons_work() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "discard",
        json!({
            "description": "Uncommitted work from before the task is never discarded.",
            "deny": {"run": "forge/pre-turn-changes", "commands": "git {checkout,restore}"},
            "tests": {"match": ["git restore a.txt"], "no_match": ["true"]},
        }),
    ));
    p.file("a.txt", "one\n").file("b.txt", "two\n").commit("init");
    p.apply();
    p.file("a.txt", "the person's work\n");
    // The turn's snapshot comes from the prompt.
    let s = p.session().prompted("tidy up");
    s.pre_tool(&s.bash("git restore a.txt")).denies("a.txt");
}

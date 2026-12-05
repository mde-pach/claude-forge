//! Spec chapter 05, capabilities (05.15–05.65).
//!
//! Not observable: none.
//!
//! Not tested (they need a capability selector's answer, and the tests use no fake selector): 05.19, 05.20,
//! 05.21–05.33 (what each trigger requests, the digest, when the selector is asked), 05.35, 05.44 (a refused key),
//! 05.45 (an answer that does not parse), 05.48 (decision lines), 05.50–05.56 (delivery of selected capabilities),
//! 05.62 and 05.64 (pack test against the selector and its answer cache).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forge_tests::{Pack, Project, Value, json};

use super::apply;
use crate::s02_packs::support::{capability, status, validate};

/// The variable the tests' selector configuration reads the key from.
const KEY_VAR: &str = "FORGE_TEST_SELECTOR_KEY";
/// An endpoint nothing listens on.
const UNREACHABLE: &str = "http://127.0.0.1:1/select";
/// The text of `acme/alpha`.
const ALPHA_TEXT: &str = "Step one.\nStep two.";
/// The opening of the disclosure (05 Formats, "The disclosure").
const DISCLOSURE: &str = "Forge asks the capability selector";

/// The pack `acme` with the on-demand capability `alpha`.
fn alpha_pack() -> Pack {
    Pack::new("acme").capability("alpha", capability("Alpha's procedure.", ALPHA_TEXT))
}

/// A project holding [`alpha_pack`].
fn alpha_project() -> Project {
    let p = Project::new();
    p.pack(&alpha_pack());
    p
}

/// `claude-forge use <name>` as the agent runs it.
fn use_cap(p: &Project, name: &str) -> forge_tests::Run {
    p.forge_cmd().from_agent().args(["use", name]).run()
}

/// Asserts `claude-forge use <name>` refuses with 05.59's message.
#[track_caller]
fn assert_not_available(p: &Project, name: &str) {
    use_cap(p, name).exit(1).stdout_empty().stderr_has(&format!(
        "No capability named \"{name}\" is available here."
    ));
}

/// Writes the selector configuration `<config>/selector.yaml` (05.47) with `endpoint`.
fn selector_config(p: &Project, endpoint: &str) {
    let path = p.sandbox().join("config/forge/selector.yaml");
    let dir = p.sandbox().join("config/forge");
    std::fs::create_dir_all(&dir)
        .unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    std::fs::write(
        &path,
        format!("protocol: noul\nendpoint: {endpoint}\nmodel: test-model\nkey_variable: {KEY_VAR}\ntimeout_ms: 500\n"),
    )
    .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}

/// `forge apply --user --yes`, consenting with `--capability-selector` when `consent`, the key variable set to `key`
/// when given.
fn apply_user(p: &Project, consent: bool, key: Option<&str>) -> forge_tests::Run {
    let mut cmd = p.forge_cmd().args(["apply", "--user", "--yes"]);
    if consent {
        cmd = cmd.arg("--capability-selector");
    }
    if let Some(key) = key {
        cmd = cmd.env(KEY_VAR, key);
    }
    let run = cmd.run();
    run.success();
    run
}

/// The selector's consent and key directory (05.40).
fn selector_dir(p: &Project) -> PathBuf {
    p.state_root().join("user/selector")
}

/// Every file below `dir`, recursively.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            if path.is_dir() {
                out.extend(files_under(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// The repository's capability log (`<state>/<repo-id>/capabilities.log`), empty when absent.
fn capability_log(p: &Project) -> String {
    files_under(&p.state_root())
        .into_iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "capabilities.log"))
        .map(|f| std::fs::read_to_string(f).unwrap_or_default())
        .collect()
}

/// The first object with `id` anywhere below `value`.
fn find_id<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if map.get("id").and_then(Value::as_str) == Some(id) {
                return Some(value);
            }
            map.values().find_map(|v| find_id(v, id))
        }
        Value::Array(items) => items.iter().find_map(|v| find_id(v, id)),
        _ => None,
    }
}

/// The `capabilities` section's entry of `id` in `forge status --json`.
#[track_caller]
fn capability_status(p: &Project, id: &str) -> Value {
    let report = status(p);
    find_id(&report["capabilities"], id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in capabilities:\n{report:#}"))
}

/// The notes recorded so far whose text mentions the selector.
fn selector_notes(p: &Project) -> Vec<Value> {
    p.take_notes()
        .into_iter()
        .filter(|n| n["text"].as_str().is_some_and(|t| t.contains("selector")))
        .collect()
}

/// A project with `acme/alpha`, applied, on a machine that consented to a selector at [`UNREACHABLE`] with a key.
fn unreachable_selector(key: &str) -> Project {
    let p = alpha_project();
    selector_config(&p, UNREACHABLE);
    apply_user(&p, true, Some(key));
    apply(&p);
    p
}

// ----- gates -----

#[test]
fn s05_15_a_capability_is_active_where_its_pack_and_when_hold_and_it_is_not_off() {
    let p = Project::new();
    p.pack(
        &alpha_pack()
            .capability(
                "gated",
                json!({"description": "Gated.", "relevant": ["The task needs gated."], "deliver": "inject",
                       "text": "Gated text.", "when": {"files": ["gate.txt"]}}),
            )
            .capability("mine", capability("Mine.", "Mine's text.")),
    );
    p.forge_yaml(json!({"decisions": {"acme/mine": "personal"}}));

    use_cap(&p, "alpha").success().stdout_has("Step one.");
    assert_not_available(&p, "gated");
    assert_not_available(&p, "mine");

    p.file("gate.txt", "x\n");
    p.personal_yaml(json!({"decisions": {"acme/mine": "personal"}}));
    use_cap(&p, "gated").success();
    use_cap(&p, "mine").success();

    p.forge_yaml(
        json!({"decisions": {"acme/alpha": {"off": "not used here"}, "acme/mine": "personal"}}),
    );
    assert_not_available(&p, "alpha");
}

#[test]
fn s05_16_an_active_capability_is_in_the_shared_record() {
    let p = alpha_project();

    apply(&p);

    p.assert_file_has("forge.lock", "acme/alpha");
}

#[test]
fn s05_17_availability_needs_its_tools_and_provisions_nothing() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .tool("forge-test-absent", json!({"description": "A tool on no machine.", "source": ["path"]}))
            .tool("sh", json!({"description": "The POSIX shell.", "source": ["path"]}))
            .capability("needs-absent", json!({"description": "Needs an absent tool.", "relevant": ["The task needs the absent tool."],
                "deliver": "on-demand", "text": "Absent.", "needs": {"tools": ["forge-test-absent"]}}))
            .capability("needs-sh", json!({"description": "Needs sh.", "relevant": ["The task needs a shell."],
                "deliver": "on-demand", "text": "Shell.", "needs": {"tools": ["sh"]}})),
    );

    apply(&p);

    use_cap(&p, "needs-sh").success();
    assert_not_available(&p, "needs-absent");
    assert!(
        !p.cache_root().join("tools/forge-test-absent").exists(),
        "apply provisioned a capability's tool"
    );
}

#[test]
fn s05_18_status_says_why_a_capability_is_not_available() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .tool("forge-test-absent", json!({"description": "A tool on no machine.", "source": ["path"]}))
            .capability("needs-absent", json!({"description": "Needs an absent tool.", "relevant": ["The task needs the absent tool."],
                "deliver": "on-demand", "text": "Absent.", "needs": {"tools": ["forge-test-absent"]}}))
            .capability("needs-dormant", json!({"description": "Needs a dormant tool.", "relevant": ["The task needs a shell."],
                "deliver": "on-demand", "text": "Shell.", "needs": {"tools": ["sh"]}})),
    )
    .pack(
        &Pack::new("dormant")
            .when(json!({"files": ["never-here.txt"]}))
            .tool("sh", json!({"description": "The POSIX shell.", "source": ["path"]})),
    );

    let absent = capability_status(&p, "acme/needs-absent").to_string();
    let dormant = capability_status(&p, "acme/needs-dormant").to_string();

    assert!(
        absent.contains("forge-test-absent is not installed on this machine"),
        "{absent}"
    );
    assert!(
        dormant.contains("sh is not a tool of an active pack"),
        "{dormant}"
    );
}

// ----- triggers and the selector -----

#[test]
fn s05_34_forge_capabilities_off_makes_no_selector_call() {
    let p = unreachable_selector("sk-forge-test-34");
    let s = p.session().env("FORGE_CAPABILITIES", "off");
    s.session_start("startup");

    s.prompt("Do the procedure.").no_opinion();

    assert!(selector_notes(&p).is_empty(), "a selector call was made");
}

#[test]
fn s05_36_without_consent_the_selector_is_never_asked() {
    let p = alpha_project();
    apply(&p);
    let s = p.session();
    s.session_start("startup");

    s.prompt("Do the procedure.");
    s.prompt("Do it again.");

    assert!(selector_notes(&p).is_empty(), "a note per trigger was left");
    let selector = status(&p)["capabilities"]["selector"].clone();
    assert_ne!(selector, json!("on"));
    assert!(
        selector.to_string().contains("consent"),
        "status does not say why: {selector}"
    );
}

#[test]
fn s05_37_apply_user_shows_the_disclosure_and_consents_only_when_told() {
    let p = Project::new();
    selector_config(&p, UNREACHABLE);

    let refused = apply_user(&p, false, Some("sk-forge-test-37"));
    assert!(
        format!("{}{}", refused.stdout, refused.stderr).contains(DISCLOSURE),
        "{refused:?}"
    );
    assert!(
        !selector_dir(&p).join("consent").exists(),
        "consent without a yes"
    );

    apply_user(&p, true, Some("sk-forge-test-37"));
    assert!(
        selector_dir(&p).join("consent").exists(),
        "--capability-selector did not consent"
    );
}

#[test]
fn s05_38_a_changed_disclosure_asks_for_consent_again() {
    let p = Project::new();
    selector_config(&p, UNREACHABLE);
    apply_user(&p, true, Some("sk-forge-test-38"));

    let same = apply_user(&p, false, None);
    selector_config(&p, "http://127.0.0.1:2/select");
    let changed = apply_user(&p, false, None);

    assert!(
        !format!("{}{}", same.stdout, same.stderr).contains(DISCLOSURE),
        "{same:?}"
    );
    assert!(
        format!("{}{}", changed.stdout, changed.stderr).contains(DISCLOSURE),
        "{changed:?}"
    );
}

#[test]
fn s05_39_the_key_is_read_from_the_variable_and_replaced_by_a_later_one() {
    let p = Project::new();
    selector_config(&p, UNREACHABLE);
    let key = || {
        std::fs::read_to_string(selector_dir(&p).join("key"))
            .unwrap_or_default()
            .trim()
            .to_string()
    };

    apply_user(&p, true, Some("sk-forge-test-first"));
    assert_eq!(key(), "sk-forge-test-first");

    apply_user(&p, false, Some("sk-forge-test-second"));
    assert_eq!(key(), "sk-forge-test-second");
}

#[test]
fn s05_40_consent_and_key_are_private_files_of_the_state_root() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new();
    selector_config(&p, UNREACHABLE);

    apply_user(&p, true, Some("sk-forge-test-40"));

    let mode = |path: PathBuf| {
        std::fs::metadata(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(selector_dir(&p)), 0o700);
    assert_eq!(mode(selector_dir(&p).join("consent")), 0o600);
    assert_eq!(mode(selector_dir(&p).join("key")), 0o600);
    for dir in [p.root().to_path_buf(), p.user_claude_dir()] {
        for file in files_under(&dir) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            assert!(
                !text.contains("sk-forge-test-40"),
                "the key is in {}",
                file.display()
            );
        }
    }
}

#[test]
fn s05_41_the_key_never_appears_in_logs_notes_or_the_record() {
    let key = "sk-forge-test-41-secret";
    let p = unreachable_selector(key);
    let s = p.session();
    s.session_start("startup");

    let prompt = s.prompt("Do the procedure.");
    let report = p.forge(["status", "--json"]);

    assert!(
        !prompt.run.stdout.contains(key) && !prompt.run.stderr.contains(key),
        "{prompt:?}"
    );
    assert!(
        !report.stdout.contains(key) && !report.stderr.contains(key),
        "{report:?}"
    );
    let key_file = selector_dir(&p).join("key");
    for file in files_under(&p.state_root())
        .into_iter()
        .chain(files_under(p.root()))
    {
        if file == key_file {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(!text.contains(key), "the key is in {}", file.display());
    }
}

#[test]
fn s05_42_hooks_never_read_the_key_from_the_session_environment() {
    let p = alpha_project();
    selector_config(&p, UNREACHABLE);
    apply_user(&p, true, None); // consent, but no key: none in apply's environment, no terminal
    apply(&p);
    let s = p.session().env(KEY_VAR, "sk-forge-test-42");
    s.session_start("startup");

    s.prompt("Do the procedure.");

    assert!(
        selector_notes(&p).is_empty(),
        "a selector call was made with the session's key"
    );
    assert!(
        status(&p)["capabilities"]["selector"]
            .to_string()
            .contains("key"),
        "status does not say the key is missing"
    );
}

#[test]
fn s05_43_an_unreachable_selector_selects_nothing_and_leaves_one_machine_note() {
    let p = unreachable_selector("sk-forge-test-43");
    let s = p.session();
    s.session_start("startup");

    let first = s.prompt("Do the procedure.");
    s.prompt("Do it again.");

    first.context_lacks("alpha");
    let notes = selector_notes(&p);
    assert_eq!(notes.len(), 1, "{notes:#?}");
    assert_eq!(notes[0]["kind"], "machine");
}

#[test]
fn s05_46_a_selector_failure_never_reaches_the_agent_nor_delays_the_hook() {
    let p = unreachable_selector("sk-forge-test-46");
    let s = p.session();
    s.session_start("startup");

    let start = Instant::now();
    let answer = s.prompt("Do the procedure.");

    assert!(
        start.elapsed() < Duration::from_secs(10),
        "the hook waited {:?}",
        start.elapsed()
    );
    answer.no_opinion();
}

#[test]
fn s05_47_a_selector_configuration_file_replaces_the_shipped_one() {
    let p = Project::new();
    selector_config(&p, "http://127.0.0.1:1/forge-test-endpoint");

    let run = apply_user(&p, false, None);

    let out = format!("{}{}", run.stdout, run.stderr);
    assert!(
        out.contains("http://127.0.0.1:1/forge-test-endpoint"),
        "{out}"
    );
    assert!(!out.contains("api.typesafe.ai"), "{out}");
}

#[test]
fn s05_49_status_lists_each_active_capability_with_delivery_and_availability() {
    let p = alpha_project();

    let alpha = capability_status(&p, "acme/alpha");

    assert_eq!(alpha["delivery"], "on-demand");
    assert_eq!(alpha["available"], true);
}

// ----- `claude-forge use` -----

#[test]
fn s05_57_use_prints_the_capability_text_and_nothing_else() {
    let p = alpha_project();

    let run = use_cap(&p, "alpha");

    run.success().stderr_empty();
    assert_eq!(run.stdout, format!("{ALPHA_TEXT}\n"));
}

#[test]
fn s05_58_use_writes_nothing_and_finds_the_project_from_the_working_directory() {
    let p = alpha_project();
    p.file("src/app.txt", "x\n").commit("init");
    let before = p.git(["status", "--porcelain", "--ignored"]);

    let run = p
        .forge_cmd()
        .from_agent()
        .cwd("src")
        .args(["use", "alpha"])
        .run();

    run.success().stdout_has("Step one.");
    assert_eq!(p.git(["status", "--porcelain", "--ignored"]), before);
}

#[test]
fn s05_59_use_refuses_a_name_that_is_not_available_here() {
    let p = Project::new();
    p.pack(
        &alpha_pack()
            .capability("review", capability("Review a.", "A."))
            .capability(
                "dormant",
                json!({"description": "Dormant.", "relevant": ["The task needs dormant."], "deliver": "on-demand",
                       "text": "Dormant.", "when": {"files": ["never-here.txt"]}}),
            ),
    )
    .pack(&Pack::new("beta").capability("review", capability("Review b.", "B.")));

    assert_not_available(&p, "no-such-capability");
    assert_not_available(&p, "dormant");
    assert_not_available(&p, "review");
    use_cap(&p, "beta/review").success().stdout_has("B.");

    let outside = Project::without_git();
    assert_not_available(&outside, "alpha");
}

#[test]
fn s05_60_a_bash_call_running_use_logs_a_load() {
    let p = alpha_project();
    p.commit("init");
    apply(&p);
    let s = p.session();
    s.session_start("startup");
    s.prompt("Do the procedure.");

    s.bash_through("claude-forge use alpha");

    let log = capability_log(&p);
    assert!(
        log.lines()
            .any(|l| l.split('\t').skip(2).collect::<Vec<_>>() == ["load", "acme/alpha"]),
        "{log}"
    );
}

#[test]
fn s05_61_capabilities_never_block_ask_or_fail_a_hook() {
    let p = unreachable_selector("sk-forge-test-61");
    let s = p.session();
    s.session_start("startup");

    s.prompt("Do the procedure.").no_opinion();
    s.pre_tool(&s.call("Agent", json!({"description": "Explore", "prompt": "Do the procedure.", "subagent_type": "Explore"})))
        .not_refused();
    let todo = s.call(
        "TodoWrite",
        json!({"todos": [{"content": "Do the procedure.", "status": "in_progress"}]}),
    );
    let answer = s.trigger(
        "PostToolUse",
        json!({"tool_name": todo.name, "tool_input": todo.input, "tool_use_id": todo.id}),
    );

    answer.not_refused();
    assert!(answer.block_reason().is_none(), "{answer:?}");
}

// ----- tests -----

#[test]
fn s05_63_a_capability_case_the_selector_cannot_answer_fails() {
    let p = Project::new();
    p.pack(&Pack::new("acme").capability(
        "alpha",
        json!({"description": "Alpha's procedure.", "relevant": ["The task asks for alpha."], "deliver": "on-demand",
               "text": ALPHA_TEXT, "tests": {"selected": ["Do alpha."]}}),
    ));

    let run = p.forge(["pack", "test", "acme/alpha"]);

    run.exit(1);
    assert!(
        format!("{}{}", run.stdout, run.stderr).contains("FAIL acme/alpha \"Do alpha.\": "),
        "{run:?}"
    );
}

#[test]
fn s05_65_two_capabilities_with_one_statement_fail_the_duplicate_relevant_lint() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .capability("one", capability("One.", "One's text."))
            .capability("two", capability("Two.", "Two's text.")),
    );

    let run = validate(&p);

    assert!(
        run.json_lines().iter().any(|i| i["message"]
            .as_str()
            .is_some_and(|m| m.contains("duplicate-relevant"))),
        "{run:?}"
    );
}

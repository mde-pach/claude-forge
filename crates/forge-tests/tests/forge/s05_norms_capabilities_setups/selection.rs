//! Spec chapter 05, capabilities: what the selector is asked and what its answers deliver (05.19–05.35, 05.44,
//! 05.45, 05.48, 05.50–05.56, 05.62, 05.64).
//!
//! Selection runs against the real capability selector (`forge_tests::Selector`): the key comes from the variable
//! the shipped selector configuration names, and a test without it fails. The statements and prompts are far
//! apart on purpose (baking bread, the moons of Jupiter, renaming a variable), so the real answers are clear-cut.
//!
//! What Forge *sends* (05.29–05.32, 05.35) is read from a loopback endpoint that records each selector call and
//! answers none (`forge_tests::HttpServer`): the request is observed, no answer is made up. 05.45 points the
//! selector at that endpoint serving a body that is not an answer.
//!
//! Not arrangeable with the real selector: 05.20 (an answer leaving a statement out, or a value outside 0 to 1:
//! its answers are not the test's to shape).

use std::fs;
use std::time::Duration;

use forge_tests::selector::{Decision, decisions, shipped, write_selector_config};
use forge_tests::{HttpServer, Pack, Project, Selector, Session, Value, contexts, json};

use super::apply;

/// The variable the recording endpoint's configuration reads its (dummy) key from.
const KEY_VAR: &str = "FORGE_TEST_SELECTOR_KEY";

const BREAD_TEXT: &str = "Knead the dough for ten minutes, then bake it at 230 C for forty minutes.";
const BREAD_STATEMENT: &str = "The task is to bake bread.";
const ORBIT_STATEMENT: &str = "The task is about the orbits of the moons of Jupiter.";
const ORBIT_LINE: &str =
    "- orbit: Moon orbit tables. To use it, run: claude-forge use orbit";

const BREAD_PROMPT: &str = "Bake a loaf of sourdough bread for dinner tonight.";
const ORBIT_PROMPT: &str = "Compute the orbital period of Io, the moon of Jupiter.";
const NEUTRAL_PROMPT: &str = "Rename the variable x to count in app.py.";

/// The on-demand heading (05.50).
const HEADING: &str = "Available if the task turns out to need them:";

/// `acme/bread`: injected, relevant to baking bread.
fn bread() -> Value {
    json!({"description": "Bread baking.", "relevant": [BREAD_STATEMENT], "deliver": "inject", "text": BREAD_TEXT})
}

/// `acme/orbit`: on-demand, relevant to Jupiter's moons.
fn orbit() -> Value {
    json!({"description": "Moon orbit tables.", "relevant": [ORBIT_STATEMENT], "deliver": "on-demand",
           "text": "Read the ephemeris tables."})
}

/// Pack `acme` with `bread` and `orbit`.
fn kitchen() -> Pack {
    Pack::new("acme").capability("bread", bread()).capability("orbit", orbit())
}

/// A started session.
fn started(p: &Project) -> Session<'_> {
    let s = p.session();
    s.session_start("startup");
    s
}

/// The capability log's decisions of session `s`.
fn decided(p: &Project, s: &Session) -> Vec<Decision> {
    decisions(&p.capability_log())
        .into_iter()
        .filter(|d| d.session == s.id())
        .collect()
}

/// The decision of `capability` (the last one), panicking with the log when there is none.
#[track_caller]
fn decision_of(p: &Project, s: &Session, capability: &str) -> Decision {
    decided(p, s)
        .into_iter()
        .rev()
        .find(|d| d.capability == capability)
        .unwrap_or_else(|| panic!("no decision about {capability}:\n{}", p.capability_log()))
}

/// The value of a decision's statement `i` (`-` is none).
fn value(d: &Decision, i: usize) -> Option<f64> {
    d.values.get(i).and_then(|v| v.parse().ok())
}

/// A tool call's PostToolUse, dispatched as Claude Code would; the added context of every entry that answered.
fn post(s: &Session, tool: &str, input: Value) -> String {
    let call = s.call(tool, input);
    contexts(&s.dispatch_call("PostToolUse", &call, Some(json!({}))))
}

// ----- the recording endpoint -----

/// A project holding `packs`, applied, on a machine that consented to a selector at a loopback endpoint that
/// records each call (and answers 404, or the file `select` of `answers` when given).
fn recorded(packs: &[Pack], answer: Option<&str>) -> (Project, HttpServer) {
    let p = Project::new();
    p.file("README.txt", "A test project.\n");
    for pack in packs {
        p.pack(pack);
    }
    p.commit("init");
    let dir = p.sandbox().join("endpoint");
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    if let Some(body) = answer {
        fs::write(dir.join("select"), body).unwrap_or_else(|e| panic!("{e}"));
    }
    let server = HttpServer::serve(dir);
    write_selector_config(&p, &format!("{}/select", server.url), KEY_VAR, 3000);
    p.forge_cmd()
        .args(["apply", "--user", "--yes", "--capability-selector"])
        .env(KEY_VAR, "sk-forge-test-recording")
        .run()
        .success();
    apply(&p);
    p.commit("apply");
    (p, server)
}

/// The bodies of the selector calls the endpoint got.
fn calls(server: &HttpServer) -> Vec<String> {
    server
        .requests()
        .into_iter()
        .filter(|r| r.path == "/select")
        .map(|r| r.body)
        .collect()
}

/// The one selector call made, panicking when there is not exactly one.
#[track_caller]
fn one_call(server: &HttpServer) -> String {
    let calls = calls(server);
    assert_eq!(calls.len(), 1, "selector calls: {calls:#?}");
    calls.into_iter().next().unwrap_or_default()
}

// ----- transcript records, as Claude Code keeps them -----

fn user_text(text: &str) -> Value {
    json!({"type": "user", "isSidechain": false, "message": {"role": "user", "content": text}})
}

fn assistant_text(text: &str) -> Value {
    json!({"type": "assistant", "isSidechain": false,
           "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}})
}

fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({"type": "assistant", "isSidechain": false,
           "message": {"role": "assistant", "content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
}

fn tool_result(id: &str, output: &str) -> Value {
    json!({"type": "user", "isSidechain": false,
           "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id, "content": output}]}})
}

// ----- the relevant gate -----

#[test]
fn s05_19_a_capability_is_selected_when_a_statement_reaches_its_threshold() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);

    let r = s.prompt(BREAD_PROMPT);

    r.has_context(BREAD_TEXT).context_lacks("orbit");
    let bread = decision_of(&p, &s, "acme/bread");
    let orbit = decision_of(&p, &s, "acme/orbit");
    assert!(bread.selected && value(&bread, 0).is_some_and(|v| v >= 0.7), "{bread:?}");
    assert!(!orbit.selected && value(&orbit, 0).is_none_or(|v| v < 0.7), "{orbit:?}");
}

// ----- triggers -----

#[test]
fn s05_21_a_prompt_requests_with_the_prompt() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);

    let r = s.prompt(ORBIT_PROMPT);

    r.has_context(ORBIT_LINE).context_lacks(BREAD_TEXT);
    assert!(decision_of(&p, &s, "acme/orbit").selected);
    assert!(!decision_of(&p, &s, "acme/bread").selected);
}

#[test]
fn s05_22_claude_codes_own_messages_are_not_triggers() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);

    for opening in [
        "<local-command-stdout>",
        "<command-name>",
        "<task-notification>",
        "<agent-message from=\"x\">",
        "<system-reminder>",
    ] {
        s.prompt(&format!("{opening}{BREAD_PROMPT}")).context_lacks(BREAD_TEXT);
    }

    assert!(decided(&p, &s).is_empty(), "{}", p.capability_log());
}

#[test]
fn s05_23_task_created_keeps_its_text_and_asks_nothing() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);

    let r = s.trigger(
        "TaskCreated",
        json!({"task_id": "7", "task_subject": "Bake bread", "task_description": BREAD_PROMPT}),
    );

    r.context_lacks(BREAD_TEXT);
    assert!(decided(&p, &s).is_empty(), "{}", p.capability_log());
}

#[test]
fn s05_24_task_started_requests_with_its_text_or_the_kept_one_once_per_task() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(NEUTRAL_PROMPT);
    s.trigger(
        "TaskCreated",
        json!({"task_id": "7", "task_subject": "Bake bread", "task_description": BREAD_PROMPT}),
    );

    let kept = post(&s, "TaskUpdate", json!({"taskId": "7", "status": "in_progress"}));
    let before = decided(&p, &s).len();
    let again = post(&s, "TaskUpdate", json!({"taskId": "7", "status": "in_progress"}));
    let own = post(
        &s,
        "TaskUpdate",
        json!({"taskId": "8", "status": "in_progress", "subject": "Io's orbit", "description": ORBIT_PROMPT}),
    );

    assert!(kept.contains(BREAD_TEXT), "the kept text did not select bread: {kept}");
    assert!(!again.contains(BREAD_TEXT), "{again}");
    assert!(own.contains(ORBIT_LINE), "the update's own text did not select orbit: {own}");
    let after_again = decided(&p, &s)[before..].iter().filter(|d| d.capability == "acme/orbit").count();
    assert_eq!(after_again, 1, "task 7 asked twice:\n{}", p.capability_log());
}

#[test]
fn s05_25_todo_started_requests_once_per_item_several_items_in_one_request() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(NEUTRAL_PROMPT);
    let todo = |items: &[&str]| {
        let todos: Vec<Value> = items
            .iter()
            .map(|c| json!({"content": c, "status": "in_progress", "activeForm": "Working"}))
            .chain([json!({"content": "Wash the dishes.", "status": "pending", "activeForm": "Washing"})])
            .collect();
        post(&s, "TodoWrite", json!({"todos": todos}))
    };
    let start = decided(&p, &s).len();

    todo(&["Sweep the kitchen floor."]);
    let after_first = decided(&p, &s).len();
    todo(&["Sweep the kitchen floor."]);
    let after_same = decided(&p, &s).len();
    let both = todo(&[BREAD_PROMPT, ORBIT_PROMPT]);
    let after_both = decided(&p, &s).len();

    assert_eq!(after_first - start, 2, "one request, one decision per candidate:\n{}", p.capability_log());
    assert_eq!(after_same, after_first, "an item already requested asked again");
    assert_eq!(after_both - after_same, 2, "two items made more than one request:\n{}", p.capability_log());
    assert!(both.contains(BREAD_TEXT) && both.contains(ORBIT_LINE), "{both}");
}

#[test]
fn s05_26_plan_approved_requests_with_the_plan() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(NEUTRAL_PROMPT);

    let given = post(&s, "ExitPlanMode", json!({"plan": format!("1. {BREAD_PROMPT}\n2. Serve it.")}));

    assert!(given.contains(BREAD_TEXT), "{given}");
}

#[test]
fn s05_27_subagent_started_requests_with_its_task_and_gives_to_the_caller() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(NEUTRAL_PROMPT);
    let before = decided(&p, &s).len();

    let reviewer = s.call(
        "Agent",
        json!({"description": "Review", "prompt": BREAD_PROMPT, "subagent_type": "quality-reviewer"}),
    );
    contexts(&s.dispatch_call("PreToolUse", &reviewer, None));
    let after_reviewer = decided(&p, &s).len();
    let agent = s.call(
        "Agent",
        json!({"description": "Bake bread", "prompt": BREAD_PROMPT, "subagent_type": "general-purpose"}),
    );
    let given = contexts(&s.dispatch_call("PreToolUse", &agent, None));

    assert_eq!(after_reviewer, before, "Forge's reviewer was a trigger");
    assert!(given.contains(BREAD_TEXT), "the caller was not given it: {given}");
}

#[test]
fn s05_28_command_failed_requests_with_the_description_never_the_output() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(NEUTRAL_PROMPT);
    let failed = |description: &str, output: &str| {
        let fields = json!({
            "tool_name": "Bash",
            "tool_input": {"command": "make loaf", "description": description},
            "tool_use_id": format!("toolu_{}", description.len()),
            "error": format!("Exit code 2\n{output}"),
            "is_interrupt": false,
        });
        contexts(&s.dispatch("PostToolUseFailure", fields))
    };

    let output_only = failed("Run the build", BREAD_PROMPT);
    let described = failed(BREAD_PROMPT, "make: *** No rule to make target 'loaf'.");

    assert!(!output_only.contains(BREAD_TEXT), "the output was sent: {output_only}");
    assert!(described.contains(BREAD_TEXT), "{described}");
}

// ----- the digest (what is sent) -----

#[test]
fn s05_29_the_digest_is_the_request_the_last_answer_and_the_newest_30_calls_each_cut() {
    let (p, server) = recorded(&[kitchen()], None);
    let s = started(&p);
    let mut records = vec![user_text("Look at the files.")];
    for i in 0..35 {
        let id = format!("toolu_r{i:02}");
        records.push(tool_use(&id, "Read", json!({"file_path": p.path(&format!("file-a{i:02}.txt")).display().to_string()})));
        records.push(tool_result(&id, "x"));
    }
    let answer = format!("{}LASTHEAD1 LASTTAIL1", "talk ".repeat(398));
    records.push(assistant_text(&answer));
    s.write_transcript(&records);
    let prompt = format!("{}HEADMARK1 TAILMARK1", "word ".repeat(1598));

    s.prompt(&prompt);

    let call = one_call(&server);
    assert!(call.contains("HEADMARK1") && !call.contains("TAILMARK1"), "the request is not cut at 8,000");
    assert!(call.contains("LASTHEAD1") && !call.contains("LASTTAIL1"), "the last answer is not cut at 2,000");
    for i in 0..5 {
        assert!(!call.contains(&format!("file-a{i:02}.txt")), "call {i} is older than the newest 30");
    }
    for i in 5..35 {
        assert!(call.contains(&format!("file-a{i:02}.txt")), "call {i} is missing");
    }
}

#[test]
fn s05_30_a_calls_target_is_its_path_or_program_and_subcommand_never_more() {
    let (p, server) = recorded(&[kitchen()], None);
    let s = started(&p);
    let root_file = p.path("src/app.py").display().to_string();
    let home_file = p.home().join("notes/plan.txt").display().to_string();
    s.write_transcript(&[
        user_text("Commit the work."),
        tool_use("toolu_1", "Read", json!({"file_path": root_file})),
        tool_result("toolu_1", "SECRET-FILE-CONTENT"),
        tool_use("toolu_2", "Read", json!({"file_path": home_file})),
        tool_result("toolu_2", "x"),
        tool_use("toolu_3", "Bash", json!({"command": "git commit -m SECRET-ARGUMENT"})),
        tool_result("toolu_3", "SECRET-TOOL-OUTPUT"),
        assistant_text("Committed."),
    ]);

    s.prompt(NEUTRAL_PROMPT);

    let call = one_call(&server);
    assert!(call.contains("src/app.py") && !call.contains(&root_file), "not repository-relative: {call}");
    assert!(call.contains("~/notes/plan.txt"), "not under ~: {call}");
    assert!(call.contains("git") && call.contains("commit"), "no program and subcommand: {call}");
    for secret in ["SECRET-ARGUMENT", "SECRET-FILE-CONTENT", "SECRET-TOOL-OUTPUT"] {
        assert!(!call.contains(secret), "{secret} was sent: {call}");
    }
}

#[test]
fn s05_31_on_a_first_prompt_the_digest_is_the_request_alone() {
    let (p, server) = recorded(&[kitchen()], None);
    let s = started(&p);
    assert!(!s.transcript_path().exists());

    s.prompt("FIRSTPROMPT1 bake bread");

    let call = one_call(&server);
    assert!(call.contains("FIRSTPROMPT1"), "{call}");
}

#[test]
fn s05_32_subagent_meta_and_summary_records_are_not_read() {
    let (p, server) = recorded(&[kitchen()], None);
    let s = started(&p);
    s.write_transcript(&[
        json!({"type": "user", "isCompactSummary": true, "message": {"role": "user", "content": "SUMMARYTEXT1"}}),
        user_text("Look around."),
        json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": "METATEXT1"}}),
        json!({"type": "assistant", "isSidechain": true, "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_s", "name": "Read", "input": {"file_path": p.path("sidechain-file1.txt").display().to_string()}},
            {"type": "text", "text": "SIDECHAINTEXT1"}
        ]}}),
        assistant_text("Looked."),
    ]);

    s.prompt(NEUTRAL_PROMPT);

    let call = one_call(&server);
    for text in ["SUMMARYTEXT1", "METATEXT1", "SIDECHAINTEXT1", "sidechain-file1.txt"] {
        assert!(!call.contains(text), "{text} was read into the digest: {call}");
    }
}

#[test]
fn s05_35_one_call_carries_the_digest_and_every_candidates_statements() {
    let (p, server) = recorded(&[kitchen()], None);
    let s = started(&p);

    s.prompt(BREAD_PROMPT);

    let call = one_call(&server);
    assert!(call.contains(BREAD_PROMPT), "{call}");
    assert!(call.contains(BREAD_STATEMENT) && call.contains(ORBIT_STATEMENT), "{call}");
}

#[test]
fn s05_33_with_no_candidate_left_the_selector_is_not_asked() {
    let p = Selector::real().project(&[Pack::new("acme").capability("bread", bread())]);
    let s = started(&p);
    s.prompt(BREAD_PROMPT).has_context(BREAD_TEXT);
    let after_first = decided(&p, &s).len();

    s.prompt("Bake another loaf of bread, a rye one this time.").context_lacks(BREAD_TEXT);

    assert_eq!(decided(&p, &s).len(), after_first, "asked with no candidate left");
}

// ----- selector failures -----

#[test]
fn s05_44_a_refused_key_selects_nothing_and_leaves_one_config_note() {
    let p = Project::new();
    p.pack(&kitchen()).commit("init");
    p.env(&shipped("key_variable"), "sk-forge-test-refused-key");
    p.forge(["apply", "--user", "--yes", "--capability-selector"]).success();
    apply(&p);
    let s = started(&p);

    s.prompt(BREAD_PROMPT).context_lacks(BREAD_TEXT);
    s.prompt(ORBIT_PROMPT).context_lacks(ORBIT_LINE);

    let notes = p.take_notes_of("config");
    assert_eq!(notes.len(), 1, "{notes:#?}");
    assert!(notes[0]["text"].to_string().contains("forge apply --user"), "{notes:#?}");
}

#[test]
fn s05_45_an_answer_that_does_not_parse_leaves_one_forge_failure_note() {
    let (p, server) = recorded(&[kitchen()], Some("this is not a selector answer"));
    let s = started(&p);

    s.prompt(BREAD_PROMPT).context_lacks(BREAD_TEXT);
    s.prompt(ORBIT_PROMPT).context_lacks(ORBIT_LINE);

    assert_eq!(calls(&server).len(), 2, "each trigger made its call (no retry)");
    let notes = p.take_notes_of("forge-failure");
    assert_eq!(notes.len(), 1, "{notes:#?}");
}

#[test]
fn s05_48_each_decision_is_one_capability_log_line() {
    let two = json!({"description": "Bread baking.", "relevant": [BREAD_STATEMENT, "The task is to make pastry."],
                     "deliver": "inject", "text": BREAD_TEXT});
    let p = Selector::real().project(&[Pack::new("acme").capability("bread", two).capability("orbit", orbit())]);
    let s = started(&p);

    s.prompt(BREAD_PROMPT);

    let log = p.capability_log();
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("\tdecision\t")).collect();
    assert_eq!(lines.len(), 2, "{log}");
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "{line}");
        assert!(fields[0].parse::<u64>().is_ok(), "no unix time: {line}");
        assert_eq!(fields[1], s.id(), "{line}");
        assert!(["selected", "not-selected"].contains(&fields[5]), "{line}");
        let values: Vec<&str> = fields[4].split(',').collect();
        let want = if fields[3] == "acme/bread" { 2 } else { 1 };
        assert_eq!(values.len(), want, "one value per statement: {line}");
        for v in values {
            assert!(v == "-" || v.parse::<f64>().is_ok_and(|v| (0.0..=1.0).contains(&v)), "{line}");
        }
    }
    assert!(decision_of(&p, &s, "acme/bread").selected);
}

// ----- delivery -----

#[test]
fn s05_50_injected_texts_in_pack_order_then_the_on_demand_lines() {
    const RYE_TEXT: &str = "Use rye flour and a long proof.";
    let p = Selector::real().project(&[
        kitchen(),
        Pack::new("beta").capability(
            "rye",
            json!({"description": "Rye bread.", "relevant": [BREAD_STATEMENT], "deliver": "inject", "text": RYE_TEXT}),
        ),
    ]);
    let s = started(&p);

    let r = s.prompt(&format!("{BREAD_PROMPT} Then compute the orbital period of Io, the moon of Jupiter."));

    let context = r.context().unwrap_or_default();
    let want = format!("{BREAD_TEXT}\n\n{RYE_TEXT}\n\n{HEADING}\n{ORBIT_LINE}");
    assert!(context.contains(&want), "{context}");
}

#[test]
fn s05_51_an_on_demand_line_names_the_command() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);

    let r = s.prompt(ORBIT_PROMPT);

    r.has_context(HEADING).has_context(ORBIT_LINE);
    let context = r.context().unwrap_or_default();
    assert!(context.lines().any(|l| l == ORBIT_LINE), "{context}");
}

#[test]
fn s05_52_a_capability_yielding_to_one_selected_is_not_given_but_logged_selected() {
    const ANY_TEXT: &str = "Any bread: flour, water, salt, yeast.";
    let p = Selector::real().project(&[kitchen().capability(
        "any-bread",
        json!({"description": "Any bread.", "relevant": [BREAD_STATEMENT], "deliver": "inject", "text": ANY_TEXT,
               "yields_to": ["acme/bread"]}),
    )]);
    let s = started(&p);

    let r = s.prompt(BREAD_PROMPT);

    r.has_context(BREAD_TEXT).context_lacks(ANY_TEXT);
    assert!(decision_of(&p, &s, "acme/any-bread").selected, "{}", p.capability_log());
}

#[test]
fn s05_53_a_capability_is_given_at_most_once_per_session() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(BREAD_PROMPT).has_context(BREAD_TEXT);

    let again = s.prompt("Bake one more loaf of bread, please.");
    let other = p.session();
    other.session_start("startup");
    let elsewhere = other.prompt(BREAD_PROMPT);

    again.context_lacks(BREAD_TEXT);
    elsewhere.has_context(BREAD_TEXT);
}

#[test]
fn s05_54_after_a_compaction_the_turns_capabilities_are_given_again() {
    let p = Selector::real().project(&[kitchen()]);
    let s = started(&p);
    s.prompt(BREAD_PROMPT).has_context(BREAD_TEXT);

    let compacted = s.session_start("compact");
    s.prompt(NEUTRAL_PROMPT);
    let later = s.session_start("compact");

    compacted.has_context(BREAD_TEXT);
    later.context_lacks(BREAD_TEXT);
}

#[test]
fn s05_55_injected_texts_over_8000_characters_become_on_demand_lines_with_a_note() {
    let big = |word: &str| format!("{word} ").repeat(1000);
    let p = Selector::real().project(&[
        Pack::new("acme").capability(
            "bread",
            json!({"description": "Bread baking.", "relevant": [BREAD_STATEMENT], "deliver": "inject", "text": big("knead")}),
        ),
        Pack::new("beta").capability(
            "rye",
            json!({"description": "Rye bread.", "relevant": [BREAD_STATEMENT], "deliver": "inject", "text": big("proof")}),
        ),
    ]);
    let s = started(&p);

    let r = s.prompt(BREAD_PROMPT);

    let context = r.context().unwrap_or_default();
    assert!(context.contains("knead knead"), "the first in pack-id order is not injected: {context}");
    assert!(!context.contains("proof proof"), "{context}");
    assert!(
        context.contains("- rye: Rye bread. To use it, run: claude-forge use rye"),
        "{context}"
    );
    let notes = p.take_notes_of("machine");
    assert!(notes.iter().any(|n| n.to_string().contains("rye")), "{notes:#?}");
}

#[test]
fn s05_56_an_on_demand_line_that_does_not_fit_is_left_out_named_and_not_given() {
    let long = format!("Moon orbit tables{}.", " and ephemerides".repeat(30));
    let p = Selector::real().project(&[Pack::new("acme")
        .capability(
            "bread",
            json!({"description": "Bread baking.", "relevant": [BREAD_STATEMENT], "deliver": "inject",
                   "text": "knead ".repeat(1330)}),
        )
        .capability(
            "orbit",
            json!({"description": long, "relevant": [ORBIT_STATEMENT], "deliver": "on-demand", "text": "Tables."}),
        )]);
    let s = started(&p);

    let first = s.prompt(&format!("{BREAD_PROMPT} Then compute the orbital period of Io, the moon of Jupiter."));
    let left_out = p.take_notes();
    let second = s.prompt(ORBIT_PROMPT);

    first.has_context("knead knead").context_lacks("claude-forge use orbit");
    assert!(left_out.iter().any(|n| n.to_string().contains("orbit")), "{left_out:#?}");
    second.has_context("claude-forge use orbit");
}

// ----- tests against the selector -----

/// Pack `acme` with `bread` holding these test prompts.
fn tested(selected: &[&str], not_selected: &[&str]) -> Pack {
    let mut cap = bread();
    cap["tests"] = json!({"selected": selected, "not_selected": not_selected});
    Pack::new("acme").capability("bread", cap)
}

#[test]
fn s05_62_pack_test_asks_the_selector_each_prompt_and_fails_a_wrong_one() {
    let selector = Selector::real();
    let p = Project::new();
    p.pack(&tested(&[BREAD_PROMPT], &[ORBIT_PROMPT]));
    selector.consent(&p);

    p.forge(["pack", "test", "acme/bread"]).success();

    p.pack(&tested(&[ORBIT_PROMPT], &[]));
    let run = p.forge(["pack", "test", "acme/bread"]);
    run.exit(1);
    let text = format!("{}{}", run.stdout, run.stderr);
    assert!(
        text.contains(&format!("FAIL acme/bread selected \"{ORBIT_PROMPT}\": values ")) && text.contains(", threshold 0.7"),
        "{run:?}"
    );
}

#[test]
fn s05_64_pack_test_keeps_each_answer_under_its_request_hash() {
    let selector = Selector::real();
    let p = Project::new();
    p.private_cache();
    p.pack(&tested(&[BREAD_PROMPT], &[ORBIT_PROMPT]));
    selector.consent(&p);
    let kept = || -> Vec<(String, std::time::SystemTime)> {
        let mut out: Vec<_> = fs::read_dir(p.selector_cache())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| {
                let modified = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                (e.file_name().to_string_lossy().into_owned(), modified)
            })
            .collect();
        out.sort();
        out
    };

    p.forge(["pack", "test", "acme/bread"]).success();
    let first = kept();
    std::thread::sleep(Duration::from_millis(1100));
    p.forge(["pack", "test", "acme/bread"]).success();
    let rerun = kept();
    p.pack(&tested(&["Bake a baguette for the picnic."], &[ORBIT_PROMPT]));
    p.forge(["pack", "test", "acme/bread"]).success();
    let changed = kept();

    assert_eq!(first.len(), 2, "one answer per prompt: {first:?}");
    let re = regex::Regex::new(r"^[0-9a-f]{64}\.json$").unwrap_or_else(|e| panic!("{e}"));
    for (name, _) in &first {
        assert!(re.is_match(name), "{name}");
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(p.selector_cache().join(name)).map(|m| m.permissions().mode() & 0o777);
        assert_eq!(mode.ok(), Some(0o600), "{name}");
    }
    assert_eq!(rerun, first, "a kept answer was asked again");
    assert_eq!(changed.len(), 3, "a changed prompt was not asked: {changed:?}");
}

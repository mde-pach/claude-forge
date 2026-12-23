//! Spec chapter 05, catalogues (05.94–05.106).
//!
//! Not observable: none.

use std::fs;

use forge_tests::fixtures::{capability, ready};
use forge_tests::report::find_id;
use forge_tests::{Pack, Project, Selector, Session, Value, json};

/// The description of [`shared`].
const HELPERS_SAYS: &str = "Helpers of this directory and the ones above.";

/// A catalogue of the functions of `shared.py` files, reached as `reach` says.
fn shared(reach: &str) -> Value {
    json!({
        "description": HELPERS_SAYS,
        "scope": {"language": "python", "files": ["**/shared.py"]},
        "entry": {"rule": {"kind": "function_definition", "has": {"field": "name", "pattern": "$NAME"}}, "name": "NAME"},
        "reach": reach,
        "tests": [{"files": {"shared.py": "def a():\n    pass\n"}, "at": "shared.py", "lists": ["a"]}],
    })
}

/// `def <name>() -> int:` returning 1, for each name.
fn defs(names: &[&str]) -> String {
    names.iter().map(|n| format!("def {n}() -> int:\n    return 1\n\n\n")).collect()
}

/// A project with `acme/shared` (`reach`) and helper files at the root, in `billing/`, `billing/invoices/`,
/// `billing/invoices/sub/` and `billing/refunds/`.
fn billing(reach: &str) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("acme").catalogue("shared", shared(reach)));
    p.file("shared.py", &defs(&["slugify"]))
        .file("billing/shared.py", &defs(&["to_cents"]))
        .file("billing/invoices/shared.py", &defs(&["format_total"]))
        .file("billing/invoices/sub/shared.py", &defs(&["deeper"]))
        .file("billing/refunds/shared.py", &defs(&["refund_window"]))
        .file("billing/invoices/create.py", "def create():\n    pass\n");
    p.commit("shared");
    p
}

/// `claude-forge use <args>` as the agent runs it, from `dir`.
fn use_from(p: &Project, dir: &str, args: &[&str]) -> forge_tests::Run {
    p.forge_cmd().from_agent().cwd(dir).arg("use").args(args).run()
}

/// The entry lines `claude-forge use shared` prints from `dir` (its description line left out).
#[track_caller]
fn listed(p: &Project, dir: &str) -> Vec<String> {
    let run = use_from(p, dir, &["shared"]);
    run.success();
    run.stdout.lines().skip(1).map(str::to_owned).collect()
}

// ----- active, entries, load -----

#[test]
fn s05_94_a_catalogue_is_active_where_its_pack_and_when_hold_and_it_is_not_off() {
    let p = billing("inherited");
    let mut gated = shared("inherited");
    gated["when"] = json!({"files": ["gate.txt"]});
    p.pack(&Pack::new("acme").catalogue("shared", gated));
    use_from(&p, ".", &["shared"]).exit(1).stderr_has("No capability named \"shared\" is available here.");
    p.file("gate.txt", "x\n");
    use_from(&p, ".", &["shared"]).success().stdout_has("shared.py:1  def slugify() -> int:");
    p.forge_yaml(json!({"decisions": {"acme/shared": {"off": "not used here"}}}));
    use_from(&p, ".", &["shared"]).exit(1);
}

#[test]
fn s05_95_an_entry_is_a_named_match_once() {
    let p = Project::new();
    let mut cat = shared("project");
    cat["entry"]["rule"] = json!({"any": [
        {"kind": "function_definition", "has": {"field": "name", "pattern": "$NAME"}},
        {"pattern": "def $NAME(): $$$"},
        {"kind": "class_definition"},
    ]});
    p.pack(&Pack::new("acme").catalogue("shared", cat));
    p.file("shared.py", "class Box:\n    pass\n\n\ndef one():\n    pass\n").commit("x");
    assert_eq!(listed(&p, "."), ["shared.py:5  def one():"]);
}

#[test]
fn s05_96_a_catalogue_that_cannot_read_entries_is_refused() {
    let p = Project::new();
    let mut no_compile = shared("project");
    no_compile["entry"]["rule"] = json!({"kind": "no_such_kind_here"});
    let mut no_var = shared("project");
    no_var["entry"]["name"] = json!("OTHER");
    let mut no_language = shared("project");
    no_language["scope"] = json!({"files": ["**/shared.py"]});
    for (cat, says) in
        [(no_compile, "/entry/rule"), (no_var, "$OTHER is not a metavariable"), (no_language, "language")]
    {
        p.pack(&Pack::new("acme").catalogue("shared", cat));
        let run = p.forge(["pack", "validate"]);
        assert_ne!(run.code, 0, "{run:?}");
        assert!(format!("{}{}", run.stdout, run.stderr).contains(says), "{says} not said:\n{run:?}");
    }
}

// ----- reach -----

#[test]
fn s05_97_entries_are_listed_nearest_first() {
    let p = billing("project");
    p.file("billing/shared.py", &defs(&["to_cents", "from_cents"])).commit("two");
    assert_eq!(
        listed(&p, "billing/invoices"),
        [
            "billing/invoices/shared.py:1  def format_total() -> int:",
            "billing/invoices/sub/shared.py:1  def deeper() -> int:",
            "billing/shared.py:1  def to_cents() -> int:",
            "billing/shared.py:5  def from_cents() -> int:",
            "billing/refunds/shared.py:1  def refund_window() -> int:",
            "shared.py:1  def slugify() -> int:",
        ]
    );
}

#[test]
fn s05_98_inherited_lists_only_the_directory_and_those_above() {
    let p = billing("inherited");
    let lines = listed(&p, "billing/invoices");
    assert_eq!(
        lines,
        [
            "billing/invoices/shared.py:1  def format_total() -> int:",
            "billing/shared.py:1  def to_cents() -> int:",
            "shared.py:1  def slugify() -> int:",
        ]
    );
}

#[test]
fn s05_99_use_prints_the_description_and_the_entries_in_reach_of_a_path() {
    let p = billing("inherited");
    let run = use_from(&p, "billing", &["shared", "invoices/create.py"]);
    run.success();
    assert_eq!(
        run.stdout,
        format!(
            "{HELPERS_SAYS}\nbilling/invoices/shared.py:1  def format_total() -> int:\nbilling/shared.py:1  def to_cents() -> int:\nshared.py:1  def slugify() -> int:\n"
        )
    );
    assert_eq!(listed(&p, "billing/refunds")[0], "billing/refunds/shared.py:1  def refund_window() -> int:");

    let empty = Project::new();
    empty.pack(&Pack::new("acme").catalogue("shared", shared("inherited")));
    empty.file("app.py", "x = 1\n").commit("x");
    let run = use_from(&empty, ".", &["shared"]);
    run.success();
    assert_eq!(run.stdout, format!("{HELPERS_SAYS}\n(none yet)\n"));
}

#[test]
fn s05_100_a_name_two_active_items_share_is_the_whole_id_whatever_their_kinds() {
    let p = billing("inherited");
    p.pack(&Pack::new("other").catalogue("shared", shared("project")));
    use_from(&p, ".", &["shared"]).exit(1);
    use_from(&p, ".", &["acme/shared"]).success().stdout_has(HELPERS_SAYS);
    use_from(&p, ".", &["other/shared"]).success();

    p.pack(&Pack::new("procs").capability("shared", capability("A procedure.", "The procedure's text.")));
    use_from(&p, ".", &["acme/shared"]).success().stdout_has(HELPERS_SAYS);

    // one catalogue and one capability share it: neither is chosen, and the agent is told the whole id
    let selector = Selector::start();
    selector.always("The task needs it.", 0.95);
    let mut procedure = capability("A procedure.", "The procedure's text.");
    procedure["relevant"] = json!(["The task needs it."]);
    procedure["deliver"] = json!("on-demand");
    let both = selector.project(&[
        Pack::new("acme").catalogue("shared", shared("project")),
        Pack::new("procs").capability("shared", procedure),
    ]);
    use_from(&both, ".", &["shared"]).exit(1).stderr_has("No capability named \"shared\" is available here.");
    use_from(&both, ".", &["acme/shared"]).success().stdout_has(HELPERS_SAYS);
    use_from(&both, ".", &["procs/shared"]).success().stdout_has("The procedure's text.");
    let s = both.session();
    s.session_start("startup");
    s.prompt("Do it.").has_context("- procs/shared: A procedure. To use it, run: claude-forge use procs/shared");

    let same = Project::new();
    same.pack(
        &Pack::new("acme")
            .catalogue("shared", shared("inherited"))
            .capability("shared", capability("A procedure.", "The procedure's text.")),
    );
    let run = same.forge(["pack", "validate"]);
    assert_ne!(run.code, 0, "{run:?}");
    assert!(format!("{}{}", run.stdout, run.stderr).contains("both named acme/shared"), "{run:?}");
}

// ----- after an edit -----

/// [`billing`]'s shared in a project ready for sessions (applied and committed), with `packs` beside them.
fn session_billing(packs: &[Pack]) -> Project {
    let mut all = vec![Pack::new("acme").catalogue("shared", shared("inherited"))];
    all.extend(packs.iter().cloned());
    let p = ready(&all);
    p.file("shared.py", &defs(&["slugify"])).file("billing/shared.py", &defs(&["to_cents"]));
    p.commit("shared");
    p
}

/// Ends the turn: a Stop, and the Stop that continues one its advice kept open (09.69).
fn end_turn(s: &Session<'_>) {
    s.stop();
    s.stop_again();
}

/// The text 05.101 gives for an edit of `billing/invoices/shared.py` adding `names`.
fn given_for(names: &str) -> String {
    format!(
        "billing/invoices/shared.py adds {names}. {HELPERS_SAYS} Already in reach of this file:\nbilling/shared.py:1  def to_cents() -> int:\nshared.py:1  def slugify() -> int:"
    )
}

#[test]
fn s05_101_an_edit_that_adds_an_entry_gives_the_entries_in_reach() {
    let p = session_billing(&[]);
    let s = p.session();
    s.prompt("add a helper");
    let c = s.write_through("billing/invoices/shared.py", &defs(&["format_total", "round_total"]));
    c.post.has_context(&given_for("format_total and round_total"));
    assert!(!c.post.context().unwrap_or_default().contains("billing/invoices/shared.py:1"), "added entries listed");

    end_turn(&s);
    s.prompt("change a helper's body");
    p.file("billing/invoices/shared.py", &defs(&["format_total"])).commit("x");
    let c = s.write_through("billing/invoices/shared.py", "def format_total() -> int:\n    return 2\n");
    assert!(!c.post.context().unwrap_or_default().contains(HELPERS_SAYS), "nothing was added");

    let alone = ready(&[Pack::new("acme").catalogue("shared", shared("inherited"))]);
    let s = alone.session();
    s.prompt("a first helper");
    let c = s.write_through("lib/shared.py", &defs(&["first"]));
    assert!(!c.post.context().unwrap_or_default().contains(HELPERS_SAYS), "nothing else is in reach");

    let many: Vec<String> = (0..45).map(|i| format!("h{i:02}")).collect();
    let names: Vec<&str> = many.iter().map(String::as_str).collect();
    p.file("shared.py", &defs(&names)).commit("many");
    let s = p.session();
    s.prompt("another helper");
    let c = s.write_through("billing/invoices/shared.py", &defs(&["format_total", "more"]));
    let context = c.post.context().unwrap_or_default();
    let shown = context.lines().filter(|l| l.contains(".py:")).count();
    assert_eq!(shown, 40, "{context}");
    assert!(context.contains("(7 more: claude-forge use shared billing/invoices)"), "{context}");
}

#[test]
fn s05_102_a_catalogue_is_given_once_per_turn() {
    let p = session_billing(&[]);
    let s = p.session();
    s.prompt("add shared");
    s.write_through("billing/invoices/shared.py", &defs(&["one"])).post.has_context(&given_for("one"));
    let again = s.write_through("billing/invoices/shared.py", &defs(&["one", "two"]));
    assert!(!again.post.context().unwrap_or_default().contains(HELPERS_SAYS), "given twice in a turn");
    end_turn(&s);
    s.prompt("and one more");
    s.write_through("billing/invoices/shared.py", &defs(&["one", "two", "three"])).post.has_context("adds three.");
}

#[test]
fn s05_103_catalogues_follow_in_id_order() {
    let mut consts = shared("inherited");
    consts["description"] = json!("Constants.");
    let p = session_billing(&[Pack::new("aaa").catalogue("consts", consts)]);
    let s = p.session();
    s.prompt("add a helper");
    let c = s.write_through("billing/invoices/shared.py", &defs(&["format_total"]));
    let context = c.post.context().unwrap_or_default();
    let (first, second) = (context.find("Constants."), context.find(HELPERS_SAYS));
    assert!(first.is_some() && second.is_some() && first < second, "{context}");
    assert!(context.contains("def slugify() -> int:\n\nbilling/invoices/shared.py adds"), "{context}");
}

#[test]
fn s05_104_a_catalogue_that_cannot_be_read_leaves_a_note() {
    let p = session_billing(&[]);
    fs::write(p.path("billing/shared.py"), b"\xff\xfe not text\n").expect("write");
    p.commit("bytes");
    let s = p.session();
    s.prompt("add a helper");
    let c = s.write_through("billing/invoices/shared.py", &defs(&["format_total"]));
    c.post.not_refused();
    assert!(!c.post.context().unwrap_or_default().contains(HELPERS_SAYS), "given though unreadable");
    let notes = p.take_notes();
    assert!(
        notes.iter().any(|n| n["kind"] == "machine" && n["text"].as_str().is_some_and(|t| t.contains("acme/shared"))),
        "{notes:#?}"
    );
}

// ----- status, tests -----

#[test]
fn s05_105_status_lists_each_active_catalogue() {
    let p = billing("inherited");
    let report = p.status_json();
    let line = find_id(&report["catalogues"], "acme/shared").cloned().unwrap_or_else(|| panic!("{report:#}"));
    assert_eq!(line, json!({"id": "acme/shared", "reach": "inherited", "entries": 5}));
}

#[test]
fn s05_106_a_catalogues_cases_list_its_entries() {
    let p = Project::new();
    let mut cat = shared("inherited");
    cat["tests"] = json!([
        {"files": {"shared.py": "def a():\n    pass\n", "x/shared.py": "def b():\n    pass\n", "y/shared.py": "def c():\n    pass\n"},
         "at": "x/app.py", "lists": ["b", "a"]},
        {"files": {"shared.py": "def a():\n    pass\n"}, "at": "shared.py", "lists": ["z"]},
    ]);
    p.pack(&Pack::new("acme").catalogue("shared", cat));
    let run = p.pack_test(&["acme/shared"]);
    let lines = run.json_lines();
    let outcome = |case: u64| lines.iter().find(|l| l["case"] == case).map(|l| l["outcome"].clone());
    assert_eq!(outcome(0), Some(json!("pass")), "{run:?}");
    assert_eq!(outcome(1), Some(json!("fail")), "{run:?}");

    let mut untested = shared("inherited");
    untested["tests"] = json!([]);
    p.pack(&Pack::new("acme").catalogue("shared", untested));
    let run = p.forge(["pack", "validate"]);
    assert_ne!(run.code, 0, "{run:?}");
}

#[test]
fn s05_106_b_a_cases_forge_yaml_is_one_of_its_files_never_its_configuration() {
    let p = Project::new();
    let mut cat = shared("inherited");
    cat["tests"] = json!([
        {"files": {"forge.yaml": "bogus: 1\n", "shared.py": "def a():\n    pass\n"}, "at": "shared.py", "lists": ["a"]},
    ]);
    p.pack(&Pack::new("acme").catalogue("shared", cat));

    let run = p.pack_test(&["acme/shared"]);

    let lines = run.json_lines();
    let outcome = lines.iter().find(|l| l["case"] == 0).map(|l| l["outcome"].clone());
    assert_eq!(outcome, Some(json!("pass")), "{run:?}");
}

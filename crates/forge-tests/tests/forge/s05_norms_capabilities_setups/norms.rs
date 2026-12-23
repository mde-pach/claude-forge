//! Spec chapter 05, norms (05.1–05.14).
//!
//! Not observable: none.

use forge_tests::{Pack, Project, json};

use super::{DEFAULTS_LINE, norms_files};
use forge_tests::fixtures::*;

/// The name `forge-<pack>-<8 hex>.md` of a unit-set norms file.
fn is_unit_set_file(name: &str, pack: &str) -> bool {
    name.strip_prefix(&format!("forge-{pack}-"))
        .and_then(|rest| rest.strip_suffix(".md"))
        .is_some_and(|hex| hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

/// A project with units `svc` and `web` (and the root), the pack `acme` given.
fn two_units(pack: Pack) -> Project {
    let p = Project::new();
    p.pack(&units_pack()).pack(&pack);
    unit(&p, "svc");
    unit(&p, "web");
    p
}

/// A role marking `<name>.toml` at the root as packaging, so a change to it rebuilds the session plan (03.51).
fn packaging_role(names: &[&str]) -> Pack {
    let files: Vec<String> = names.iter().map(|n| format!("{n}.toml")).collect();
    Pack::new("manifests").role(
        "test-manifests",
        json!({"description": "Manifests of the test packs.", "files": files, "marks": ["packaging"]}),
    )
}

/// Every added context of a write's PostToolUse and PostToolBatch, joined.
fn contexts(cycle: &forge_tests::Cycle) -> String {
    [&cycle.post, &cycle.batch].iter().filter_map(|r| r.context()).collect::<Vec<_>>().join("\n")
}

#[test]
fn s05_1_a_norm_without_when_holds_wherever_its_pack_is_active() {
    let p = two_units(Pack::new("acme").norm("Acme holds everywhere."));

    p.apply();

    p.assert_file_has(".claude/rules/forge-acme.md", "Acme holds everywhere.");
    assert_eq!(norms_files(&p, "acme").len(), 1, "one file for a norm of every unit");
}

#[test]
fn s05_2_a_norm_with_when_holds_only_where_its_condition_holds() {
    let p = two_units(
        Pack::new("acme")
            .norm("Acme holds everywhere.")
            .norm_with(json!({"text": "Only where special.txt is.", "when": {"files": ["special.txt"]}})),
    );
    p.file("svc/special.txt", "x\n");

    p.apply();

    p.assert_file_lacks(".claude/rules/forge-acme.md", "Only where special.txt is.");
    let files = norms_files(&p, "acme-");
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].1.contains("Only where special.txt is."), "{files:?}");
}

#[test]
fn s05_2_b_a_norm_naming_a_rule_holds_while_the_rule_binds_the_project() {
    // the norm says what the rule does: it is written while the rule is active, and not once the project switches
    // the rule off
    let p = Project::new();
    p.file("app.txt", "x\n");
    p.pack(&marked("acme").norm_with(json!({"text": "Marked files are marked.", "when": {"rules": ["acme/marker"]}})));

    p.apply();
    p.assert_file_has(".claude/rules/forge-acme.md", "Marked files are marked.");

    p.forge_yaml(json!({"decisions": {"acme/marker": {"off": "not here"}}}));
    p.apply();
    assert!(norms_files(&p, "acme").iter().all(|(_, text)| !text.contains("Marked files are marked.")));
}

#[test]
fn s05_3_one_norms_file_per_pack_and_unit_set() {
    let p = two_units(
        Pack::new("acme")
            .norm("Everywhere.")
            .norm_with(json!({"text": "In svc.", "when": {"files": ["svc-only.txt"]}}))
            .norm_with(json!({"text": "In web.", "when": {"files": ["web-only.txt"]}}))
            .child(Pack::new("api").norm("The api child's norm.")),
    );
    p.file("svc/svc-only.txt", "x\n").file("web/web-only.txt", "x\n");

    p.apply();

    let names: Vec<String> = norms_files(&p, "acme").into_iter().map(|(n, _)| n).collect();
    assert!(names.contains(&"forge-acme.md".to_string()), "{names:?}");
    assert!(names.contains(&"forge-acme-api.md".to_string()), "a child's `/` becomes `-`: {names:?}");
    let unit_sets: Vec<&String> = names.iter().filter(|n| is_unit_set_file(n, "acme")).collect();
    assert_eq!(unit_sets.len(), 2, "one file per distinct unit set: {names:?}");
    assert_eq!(names.len(), 4, "a set with no norm gets no file: {names:?}");
}

#[test]
fn s05_4_a_norms_file_holds_its_norms_in_order_one_blank_line_apart() {
    let p = Project::new();
    p.pack(&Pack::new("acme").norm("First norm.").norm("Second norm.").norm("Third norm."));

    p.apply();

    p.assert_file_has(".claude/rules/forge-acme.md", "First norm.\n\nSecond norm.\n\nThird norm.");
}

#[test]
fn s05_5_a_norm_already_written_by_an_earlier_pack_is_left_out() {
    let p = Project::new();
    p.pack(&Pack::new("acme").norm("Shared truth."))
        .pack(&Pack::new("beta").norm("  Shared truth.\n").norm("Beta's own."));

    p.apply();

    p.assert_file_has(".claude/rules/forge-acme.md", "Shared truth.");
    p.assert_file_lacks(".claude/rules/forge-beta.md", "Shared truth.");
    p.assert_file_has(".claude/rules/forge-beta.md", "Beta's own.");
}

#[test]
fn s05_6_a_norms_file_without_the_root_unit_starts_with_paths_frontmatter() {
    let p = two_units(Pack::new("acme").norm_with(json!({"text": "In the units.", "when": {"files": ["unit.toml"]}})));

    p.apply();

    let files = norms_files(&p, "acme-");
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].1.starts_with("---\npaths:\n  - \"svc/**\"\n  - \"web/**\"\n---\n"), "{}", files[0].1);
}

#[test]
fn s05_7_the_first_norms_file_without_frontmatter_starts_with_the_defaults_line() {
    // `aa` sorts before every bundled pack's norms file; `ab` after it.
    let p = Project::new();
    p.pack(&Pack::new("aa").norm("Norm of aa.")).pack(&Pack::new("ab").norm("Norm of ab."));

    p.apply();

    p.assert_file_eq(".claude/rules/forge-aa.md", &format!("{DEFAULTS_LINE}\n\nNorm of aa.\n"));
    p.assert_file_lacks(".claude/rules/forge-ab.md", DEFAULTS_LINE);
}

#[test]
fn s05_8_machines_with_the_same_committed_files_write_identical_norms_files() {
    let make = |extra: bool| {
        let p = Project::new();
        p.pack(
            &Pack::new("acme")
                .norm("Always.")
                .norm_with(json!({"text": "Only with local.txt.", "when": {"files": ["local.txt"]}})),
        );
        p.file(".gitignore", "local.txt\n").commit("init");
        if extra {
            // Another machine: an ignored file, and a variable a run atom would read.
            p.file("local.txt", "mine\n").env("ACME_MACHINE", "other");
        }
        p.apply();
        p.read(".claude/rules/forge-acme.md")
    };

    assert_eq!(make(false), make(true));
}

#[test]
fn s05_9_a_norms_file_no_longer_wanted_is_deleted_by_the_next_apply() {
    let p = Project::new();
    p.pack(&Pack::new("acme").when(json!({"files": ["flag.txt"]})).norm("Acme is here."));
    p.file("flag.txt", "x\n");
    p.apply();
    p.assert_exists(".claude/rules/forge-acme.md");

    p.remove("flag.txt");
    p.apply();

    p.assert_absent(".claude/rules/forge-acme.md");
}

#[test]
fn s05_10_the_user_level_writes_no_norms_file() {
    let p = Project::new();

    p.apply_user();

    let rules = p.user_claude_dir().join("rules");
    let forge_files: Vec<String> = std::fs::read_dir(&rules)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("forge-"))
                .collect()
        })
        .unwrap_or_default();
    assert!(forge_files.is_empty(), "{forge_files:?}");
}

#[test]
fn s05_11_a_pack_that_became_active_in_the_session_tells_its_norms_once() {
    let p = Project::new();
    p.pack(&packaging_role(&["late"]))
        .pack(&Pack::new("late").when(json!({"files": ["late.toml"]})).norm("Late is now true."));
    p.commit("init");
    p.apply();
    let s = p.session();
    s.session_start("startup");
    s.prompt("add late.toml");

    let first = contexts(&s.write_through("late.toml", "x = 1\n"));
    let second = contexts(&s.write_through("late.toml", "x = 2\n"));

    assert!(first.contains("This project now uses late:"), "{first}");
    assert!(first.contains("Late is now true."), "{first}");
    assert!(!first.contains(DEFAULTS_LINE), "{first}");
    assert!(!second.contains("This project now uses late:"), "once per session: {second}");
}

#[test]
fn s05_11_b_two_hooks_at_once_tell_a_packs_norms_once() {
    let p = Project::new();
    p.pack(&packaging_role(&["late"]))
        .pack(&Pack::new("late").when(json!({"files": ["late.toml"]})).norm("Late is now true."));
    p.commit("init");
    p.apply();
    let s = p.session();
    s.session_start("startup");
    s.prompt("add late.toml");
    let (a, b) = (s.write("a.txt", "x\n"), s.write("b.txt", "x\n"));
    for c in [&a, &b] {
        s.pre_tool(c);
    }
    p.file("a.txt", "x\n").file("b.txt", "x\n").file("late.toml", "x = 1\n");

    let posts = s.post_tools_at_once(&[(&a, json!({"type": "create"})), (&b, json!({"type": "create"}))]);
    let batch = s.batch_end(&[&a, &b]);

    let told = posts.iter().chain([&batch]).filter_map(|r| r.context()).filter(|c| c.contains("uses late:")).count();
    assert_eq!(told, 1, "{posts:?}\n{batch:?}");
}

#[test]
fn s05_12_norms_that_stopped_holding_are_retracted_once() {
    let p = Project::new();
    p.pack(&packaging_role(&["gone"]))
        .pack(&Pack::new("gone").when(json!({"files": ["gone.toml"]})).norm("Gone is here."))
        .pack(
            &Pack::new("stay")
                .norm("Stay always.")
                .norm_with(json!({"text": "Stay with gone.toml.", "when": {"files": ["gone.toml"]}})),
        );
    p.file("gone.toml", "x = 1\n").commit("init");
    p.apply();
    let s = p.session();
    s.session_start("startup");
    s.prompt("drop gone.toml");

    let first = contexts(&s.bash_through("rm gone.toml"));
    let second = contexts(&s.write_through("other.txt", "x\n"));

    assert!(first.contains("This no longer applies: Stay with gone.toml."), "{first}");
    assert!(first.contains("This project no longer uses gone."), "{first}");
    assert!(!second.contains("no longer"), "once per session: {second}");
}

#[test]
fn s05_13_retractions_come_before_newly_active_packs() {
    let p = Project::new();
    p.pack(&packaging_role(&["gone", "late"]))
        .pack(&Pack::new("gone").when(json!({"files": ["gone.toml"]})).norm("Gone is here."))
        .pack(&Pack::new("late").when(json!({"files": ["late.toml"]})).norm("Late is here."));
    p.file("gone.toml", "x = 1\n").commit("init");
    p.apply();
    let s = p.session();
    s.session_start("startup");
    s.prompt("swap the manifests");

    let text = contexts(&s.bash_through("rm gone.toml && echo 'x = 1' > late.toml"));

    let retracted = text.find("This project no longer uses gone.").unwrap_or_else(|| panic!("{text}"));
    let added = text.find("This project now uses late:").unwrap_or_else(|| panic!("{text}"));
    assert!(retracted < added, "{text}");
}

#[test]
fn s05_14_no_hook_writes_a_norms_file() {
    let p = Project::new();
    p.pack(&packaging_role(&["gone"]))
        .pack(&Pack::new("gone").when(json!({"files": ["gone.toml"]})).norm("Gone is here."));
    p.file("gone.toml", "x = 1\n").commit("init");
    p.apply();
    let before = p.read(".claude/rules/forge-gone.md");
    let s = p.session();
    s.session_start("startup");
    s.prompt("drop gone.toml");

    s.bash_through("rm gone.toml");
    s.stop();

    p.assert_file_eq(".claude/rules/forge-gone.md", &before);
}

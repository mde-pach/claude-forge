//! Load refusals (spec 02), case by case: project files held in memory, loaded with no bundled pack and no pack code.
//! Each case names the file and the JSON pointer its load issue is at. The behaviour suite (crates/forge-tests) keeps
//! what needs a command: the message, the exit code, the commands a load issue stops.

use forge_packs::ids::DataName;
use forge_packs::model::code::Builtin;
use forge_packs::{BundledChecks, Catalog, CodeKind, FileTree, Inputs, Inventory, Issue, IssueLevel};
use rstest::rstest;
use serde_json::Value;

/// No pack code.
struct NoCode;

impl Inventory for NoCode {
    fn code(&self) -> Vec<(CodeKind, String)> {
        Vec::new()
    }

    fn builtins(&self) -> Vec<(String, Builtin)> {
        Vec::new()
    }

    fn grammars(&self) -> Vec<String> {
        Vec::new()
    }

    fn data_schema(&self, _: &DataName) -> Option<Value> {
        None
    }

    fn check_ast_grep(&self, _: &str, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

/// A pack manifest.
const PACK: &str = "description: A test pack.\n";
/// A user-level pack manifest.
const USER_PACK: &str = "description: A test pack.\nlevel: user\n";
/// A grep rule that loads.
const MARKER: &str = r#"
description: No MARK left in text files.
scope: {files: ["**/*.txt"]}
enforce:
  - grep: {pattern: MARK}
tests:
  match: [{files: {a.txt: "MARK\n"}}]
  no_match: [{files: {a.txt: "x\n"}}]
"#;

/// A role that loads.
const ROLE: &str = "description: Stuff.\nfiles: [\"s/**\"]\n";
/// A capability that loads.
const CAPABILITY: &str =
    "description: A helper procedure.\nrelevant: [The task asks for it.]\ndeliver: on-demand\ntext: Do it this way.\n";

/// The load issues of the project files `files` (path below `.forge/` → text).
fn issues(files: &[(&str, &str)]) -> Vec<Issue> {
    let inputs = Inputs {
        bundled: FileTree::empty(),
        project: FileTree::project_from_files(files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec()))),
        bundled_checks: BundledChecks::Full,
    };
    match Catalog::load(&inputs, &NoCode) {
        Ok(_) => Vec::new(),
        Err(issues) => issues.into_vec().into_iter().filter(|i| i.level == IssueLevel::Error).collect(),
    }
}

/// `MARKER` with one more top-level line.
fn marker_with(line: &str) -> String {
    format!("{}{line}\n", MARKER.trim_start())
}

/// What the cases below change loads as it is: each refusal is for the one change its case makes.
#[test]
fn the_base_files_load() {
    let base = [
        ("packs/acme/pack.yaml", PACK),
        ("packs/acme/rules/marker.yaml", MARKER),
        ("packs/acme/roles/stuff.yaml", ROLE),
        ("packs/acme/capabilities/helper.yaml", CAPABILITY),
        ("packs/acme/sub/pack.yaml", PACK),
        ("packs/mine/pack.yaml", USER_PACK),
    ];
    assert_eq!(issues(&base), []);
}

#[rstest]
// 02.6: ids and stems are lower kebab case
#[case::s02_6_a_pack_id(&[("packs/Acme/pack.yaml", PACK)], "Acme", "")]
#[case::s02_6_a_rule_stem(&[("packs/acme/pack.yaml", PACK), ("packs/acme/rules/No_Mark.yaml", MARKER)], "No_Mark.yaml", "")]
// 02.16: a `packs` condition naming the pack itself or its own subtree
#[case::s02_16_itself(&[("packs/one/pack.yaml", "description: One.\nwhen: {packs: [one]}\n")], "packs/one/pack.yaml", "/when")]
#[case::s02_16_its_subtree(
    &[("packs/one/pack.yaml", "description: One.\nwhen: {packs: [one/sub]}\n"), ("packs/one/sub/pack.yaml", PACK)],
    "packs/one/pack.yaml",
    "/when"
)]
// 02.17: a child's level is its root's
#[case::s02_17_a_childs_level(
    &[("packs/acme/pack.yaml", PACK), ("packs/acme/sub/pack.yaml", "description: Sub.\nlevel: project\n")],
    "packs/acme/sub/pack.yaml",
    "/level"
)]
// 02.18: a user-level pack has no `when`
#[case::s02_18_a_user_pack_when(&[("packs/mine/pack.yaml", "description: Mine.\nlevel: user\nwhen: {files: [x]}\n")], "packs/mine/pack.yaml", "/when")]
// 02.19: a user-level pack holds no project kinds
#[case::s02_19_rules(&[("packs/mine/pack.yaml", USER_PACK), ("packs/mine/rules/marker.yaml", MARKER)], "packs/mine/", "")]
#[case::s02_19_norms(&[("packs/mine/pack.yaml", "description: Mine.\nlevel: user\nnorms: [{text: Be kind.}]\n")], "packs/mine/pack.yaml", "/norms")]
#[case::s02_19_roles(
    &[("packs/mine/pack.yaml", USER_PACK), ("packs/mine/roles/stuff.yaml", ROLE)],
    "packs/mine/",
    ""
)]
#[case::s02_19_a_capability_when(
    &[
        ("packs/mine/pack.yaml", USER_PACK),
        ("packs/mine/capabilities/helper.yaml", &format!("{CAPABILITY}when: {{files: [x]}}\n")),
    ],
    "packs/mine/capabilities/helper.yaml",
    "/when"
)]
fn a_pack_layout_is_refused(#[case] files: &[(&str, &str)], #[case] file: &str, #[case] pointer: &str) {
    assert_refused(&issues(files), file, pointer);
}

#[rstest]
// 02.48: YAML is plain core schema
#[case::s02_48_an_anchor("hint: &d No MARK.\naccept_hint: *d\n", "")]
#[case::s02_48_a_tag("hint: !custom No MARK.\n", "")]
#[case::s02_48_a_duplicate_key("description: No MARK again.\n", "")]
#[case::s02_48_yes_is_a_string("accept_hint: yes\n", "/accept_hint")]
// 02.49: an undefined field
#[case::s02_49_id("id: x\n", "/id")]
#[case::s02_49_name("name: x\n", "/name")]
#[case::s02_49_tool("tool: x\n", "/tool")]
#[case::s02_49_colour("colour: x\n", "/colour")]
fn a_rule_file_is_refused(#[case] line: &str, #[case] pointer: &str) {
    let rule = marker_with(line);
    let issues = issues(&[("packs/acme/pack.yaml", PACK), ("packs/acme/rules/marker.yaml", &rule)]);
    assert_refused(&issues, "packs/acme/rules/marker.yaml", pointer);
}

/// Asserts a load issue whose file contains `file` and whose pointer starts with `pointer`.
#[track_caller]
fn assert_refused(issues: &[Issue], file: &str, pointer: &str) {
    assert!(
        issues.iter().any(|i| i.file.contains(file) && i.pointer.starts_with(pointer)),
        "no load issue at {file} {pointer}: {issues:#?}"
    );
}

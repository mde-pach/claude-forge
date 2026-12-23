//! The condition evaluator (spec 03.1–03.13, 03 Formats "Condition"), case by case: a project pack whose `when` is
//! the condition, loaded from a directory of its own, judged at plan time over a repository held in memory. The behaviour suite
//! (crates/forge-tests, chapter 03) checks the conditions through the binary; this table checks the atoms and the
//! logic.

use std::collections::BTreeMap;

use forge_model::ports::CodeFailure;
use forge_model::{EcosystemCode, Moment, PlanState, ProjectFacts, ReadFile, RepoFiles, Truth, UnitId};
use forge_packs::ids::{DataName, PackId};
use forge_packs::model::code::{Builtin, CodeEntry, Declared, Locked, kind};

use forge_packs::{BundledChecks, Catalog, CodeKind, CodeRef, FileTree, Inputs, Inventory, ProjectConfig};
use rstest::rstest;
use serde_json::{Value, json};

/// No pack code: the conditions here name none.
struct NoCode;

impl Inventory for NoCode {
    fn code(&self) -> Vec<(CodeKind, String)> {
        Vec::new()
    }

    fn code_issues(&self, _: &[&CodeEntry]) -> Vec<String> {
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

    fn data_refusal(&self, _: &DataName, _: &Value) -> Option<(String, String)> {
        None
    }

    fn check_ast_grep(&self, _: &forge_packs::model::ast::AstRule) -> Result<(), String> {
        Ok(())
    }
}

impl EcosystemCode for NoCode {
    fn read_form(&self, _: &CodeRef<kind::Form>, _: &Value) -> Result<Vec<Declared>, CodeFailure> {
        Ok(Vec::new())
    }

    fn read_lock(&self, _: &CodeRef<kind::LockReader>, _: &str) -> Result<Vec<Locked>, CodeFailure> {
        Ok(Vec::new())
    }

    fn normalise(&self, _: &CodeRef<kind::Names>, name: &str) -> String {
        name.to_owned()
    }
}

/// A repository held in memory: path → text.
struct Files(BTreeMap<String, String>);

impl ReadFile for Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(path).map(|t| t.clone().into_bytes())
    }
}

/// The truth of `when` (a pack's condition) in the root unit of a repository holding `files`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test of the model alone builds its own catalog and facts from a pack of its own"
)]
fn truth(when: Value, files: &[(&str, &str)]) -> Truth {
    let pack = json!({"description": "The condition under test.", "when": when});
    let packs = tempfile::tempdir().expect("a temporary directory");
    std::fs::create_dir(packs.path().join("c")).expect("the pack's directory");
    std::fs::write(packs.path().join("c/pack.yaml"), pack.to_string()).expect("the pack");
    std::fs::create_dir(packs.path().join("c/data")).expect("the pack's data");
    let formats = json!({"*.toml": "toml", "*.json": "jsonc", "*.cfg": "ini"});
    std::fs::write(packs.path().join("c/data/config-formats.yaml"), formats.to_string()).expect("the pack's data");
    let inputs = Inputs {
        bundled: FileTree::empty(),
        project: FileTree::packs_dir(packs.path(), "packs").expect("the pack reads"),
        bundled_checks: BundledChecks::Full,
    };
    let catalog = Catalog::load(&inputs, &NoCode).unwrap_or_else(|e| panic!("the condition loads: {e:?}"));
    let files: BTreeMap<String, String> = files.iter().map(|(p, t)| ((*p).to_owned(), (*t).to_owned())).collect();
    let repo = RepoFiles::new(files.keys().cloned().collect(), Box::new(Files(files)));
    let facts = ProjectFacts::gather(&catalog, &ProjectConfig::default(), &NoCode, repo).expect("the facts read");
    let pack = catalog.pack(&PackId::parse("c").expect("a pack id")).expect("the pack");
    let condition = &pack.when;
    let state = PlanState::default();
    facts.judge(Moment::Plan, &state).eval(condition, UnitId::ROOT).truth
}

const REPO: &[(&str, &str)] = &[
    ("README.md", "# app\n"),
    ("src/app.py", "import os\nprint('TODO later')\n"),
    (".github/workflows/ci.yml", "on: push\n"),
    ("pyproject.toml", "[project]\nname = \"app\"\n\n[tool.ruff]\nline-length = 100\nselect = [\"E\"]\n"),
    ("package.json", "{\"name\": \"app\", \"private\": true}\n"),
];

#[rstest]
#[case::s03_1_files(json!({"files": ["**/*.py"]}), Truth::True)]
#[case::s03_1_files_none(json!({"files": ["**/*.rs"]}), Truth::False)]
#[case::s03_16_hidden_by_wildcard(json!({"files": ["**/*.yml"]}), Truth::False)]
#[case::s03_16_hidden_named(json!({"files": [".github/**/*.yml"]}), Truth::True)]
#[case::directory_glob(json!({"files": ["src/"]}), Truth::True)]
#[case::content(json!({"content": {"files": ["**/*.py"], "pattern": "TODO"}}), Truth::True)]
#[case::content_anchored(json!({"content": {"files": ["**/*.py"], "pattern": "^TODO"}}), Truth::False)]
#[case::key_holds(json!({"key": {"file": "pyproject.toml", "at": "tool.ruff"}}), Truth::True)]
#[case::key_missing(json!({"key": {"file": "pyproject.toml", "at": "tool.black"}}), Truth::False)]
#[case::key_equals(json!({"key": {"file": "pyproject.toml", "at": "tool.ruff.line-length", "equals": 100}}), Truth::True)]
#[case::key_is(json!({"key": {"file": "package.json", "at": "private", "is": "bool"}}), Truth::True)]
#[case::key_is_other(json!({"key": {"file": "package.json", "at": "name", "is": "list"}}), Truth::False)]
#[case::key_matches(json!({"key": {"file": "pyproject.toml", "at": "tool.ruff.select", "matches": "^E$"}}), Truth::True)]
#[case::key_file_parses(json!({"key": {"file": "package.json", "at": ""}}), Truth::True)]
#[case::key_file_absent(json!({"key": {"file": "setup.cfg", "at": ""}}), Truth::False)]
#[case::s03_2_mapping_is_all(json!({"files": ["**/*.py"], "content": {"files": ["README.md"], "pattern": "nope"}}), Truth::False)]
#[case::all(json!({"all": [{"files": ["**/*.py"]}, {"files": ["README.md"]}]}), Truth::True)]
#[case::any(json!({"any": [{"files": ["**/*.rs"]}, {"files": ["README.md"]}]}), Truth::True)]
#[case::any_none(json!({"any": [{"files": ["**/*.rs"]}, {"files": ["*.go"]}]}), Truth::False)]
#[case::not(json!({"not": {"files": ["**/*.rs"]}}), Truth::True)]
#[case::not_not(json!({"not": {"not": {"files": ["**/*.py"]}}}), Truth::True)]
#[case::exclusion(json!({"files": ["**/*.py", "!src/**"]}), Truth::False)]
fn condition_at_plan_time(#[case] when: Value, #[case] want: Truth) {
    assert_eq!(truth(when, REPO), want);
}

#[test]
fn an_empty_repository_holds_no_files_atom() {
    assert_eq!(truth(json!({"files": ["**"]}), &[]), Truth::False);
    assert_eq!(truth(json!({"not": {"files": ["**"]}}), &[]), Truth::True);
}

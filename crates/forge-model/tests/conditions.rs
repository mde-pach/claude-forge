//! The condition evaluator (spec 03.1–03.13, 03 Formats "Condition"), case by case: a project pack whose `when` is
//! the condition, loaded beside the bundled packs, judged at plan time over a repository held in memory. The behaviour suite
//! (crates/forge-tests, chapter 03) checks the conditions through the binary; this table checks the atoms and the
//! logic.

use std::collections::BTreeMap;

use forge_model::ports::CodeFailure;
use forge_model::{EcosystemCode, Moment, PlanState, ProjectFacts, ReadFile, RepoFiles, Truth, UnitId};
use forge_packs::ids::PackId;
use forge_packs::model::code::{Declared, Locked, kind};
use forge_packs::{CodeRef, ProjectConfig};
use forge_test_packs::Load;
use forge_tests::{Pack, Value, json};
use rstest::rstest;

/// No dependency is read: the conditions here name none.
struct NoCode;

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
    reason = "a test of the model alone builds the facts of a repository held in memory"
)]
fn truth(when: Value, files: &[(&str, &str)]) -> Truth {
    let load = Load::new();
    let sources = json!({"description": "The sources.", "files": ["src/**"]});
    load.pack(&Pack::new("c").when(when).role("acme-sources", sources));
    let catalog = load.catalog().unwrap_or_else(|e| panic!("the condition loads: {e}"));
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
#[case::content(json!({"files": ["**/*.py"], "content": "TODO"}), Truth::True)]
#[case::content_anchored(json!({"files": ["**/*.py"], "content": "^TODO"}), Truth::False)]
#[case::key_holds(json!({"key": "tool.ruff", "file": "pyproject.toml"}), Truth::True)]
#[case::key_missing(json!({"key": "tool.black", "file": "pyproject.toml"}), Truth::False)]
#[case::key_equals(json!({"key": "tool.ruff.line-length", "file": "pyproject.toml", "equals": 100}), Truth::True)]
#[case::key_is(json!({"key": "private", "file": "package.json", "is": "bool"}), Truth::True)]
#[case::key_is_other(json!({"key": "name", "file": "package.json", "is": "list"}), Truth::False)]
#[case::key_matches(json!({"key": "tool.ruff.select", "file": "pyproject.toml", "matches": "^E$"}), Truth::True)]
#[case::key_file_parses(json!({"key": "", "file": "package.json"}), Truth::True)]
#[case::key_file_absent(json!({"key": "", "file": "setup.cfg"}), Truth::False)]
#[case::s03_2_mapping_is_all(json!({"files": ["**/*.py"], "key": "tool.black", "file": "pyproject.toml"}), Truth::False)]
#[case::all(json!({"all": [{"files": ["**/*.py"]}, {"files": ["README.md"]}]}), Truth::True)]
#[case::any(json!({"any": [{"files": ["**/*.rs"]}, {"files": ["README.md"]}]}), Truth::True)]
#[case::any_none(json!({"any": [{"files": ["**/*.rs"]}, {"files": ["*.go"]}]}), Truth::False)]
#[case::not(json!({"not": {"files": ["**/*.rs"]}}), Truth::True)]
#[case::not_not(json!({"not": {"not": {"files": ["**/*.py"]}}}), Truth::True)]
#[case::one_for_a_list(json!({"files": "README.md"}), Truth::True)]
#[case::role(json!({"files": ["@acme-sources"]}), Truth::True)]
#[case::role_out(json!({"files": ["**/*.py", "!@acme-sources"]}), Truth::False)]
#[case::exclusion(json!({"files": ["**/*.py", "!src/**"]}), Truth::False)]
fn condition_at_plan_time(#[case] when: Value, #[case] want: Truth) {
    assert_eq!(truth(when, REPO), want);
}

#[test]
fn an_empty_repository_holds_no_files_atom() {
    assert_eq!(truth(json!({"files": ["**"]}), &[]), Truth::False);
    assert_eq!(truth(json!({"not": {"files": ["**"]}}), &[]), Truth::True);
}

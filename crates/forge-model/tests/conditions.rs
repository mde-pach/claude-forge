//! The condition evaluator (spec 03.1–03.13, 03 Formats "Condition"), case by case: a project pack whose `when` is
//! the condition, loaded beside the bundled packs, judged at plan time over a repository held in memory. The behaviour suite
//! (crates/forge-tests, chapter 03) checks the conditions through the binary; this table checks the atoms and the
//! logic.

use std::collections::BTreeMap;

use forge_core::version::DepVersion;
use forge_model::{EcosystemCode, Moment, PlanState, ProjectFacts, ReadFile, RepoFiles, Truth};
use forge_packs::ids::PackId;
use forge_packs::model::code::{Allowed, Written, kind};
use forge_packs::{CodeRef, ProjectConfig};
use forge_test_packs::Load;
use forge_tests::{Pack, Value, json};
use rstest::rstest;

/// No dependency is read: the conditions here name none.
struct NoCode;

impl EcosystemCode for NoCode {
    fn read_form(&self, _: &CodeRef<kind::Form>, _: &Value) -> Vec<Written> {
        Vec::new()
    }

    fn read_version(&self, _: &CodeRef<kind::Versions>, _: &str) -> Allowed {
        Allowed { version: DepVersion::Unreadable, range: None }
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
fn truth(when: Value, files: &[(&str, &str)]) -> Truth {
    truth_in("", when, files)
}

/// [`truth`] in the unit at `dir`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test of the model alone builds the facts of a repository held in memory"
)]
fn truth_in(dir: &str, when: Value, files: &[(&str, &str)]) -> Truth {
    let load = Load::new();
    let sources = json!({"description": "The sources.", "files": ["src/**"]});
    load.pack(&Pack::new("c").when(when).role("acme-sources", sources));
    let catalog = load.catalog().unwrap_or_else(|e| panic!("the condition loads: {e}"));
    let files: BTreeMap<String, String> = files.iter().map(|(p, t)| ((*p).to_owned(), (*t).to_owned())).collect();
    let repo = RepoFiles::new(files.keys().cloned().collect(), Box::new(Files(files)));
    let facts = ProjectFacts::gather(&catalog, &ProjectConfig::default(), &NoCode, repo).expect("the facts read");
    let pack = catalog.pack(&PackId::parse("c").expect("a pack id")).expect("the pack");
    let condition = &pack.when;
    let unit = facts.units().of_dir(dir).unwrap_or_else(|| panic!("{dir:?} is a unit"));
    let state = PlanState::default();
    facts.judge(Moment::Plan, &state).eval(condition, unit).truth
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
#[case::key_holds(json!({"key": "tool.ruff", "files": "pyproject.toml"}), Truth::True)]
#[case::key_missing(json!({"key": "tool.black", "files": "pyproject.toml"}), Truth::False)]
#[case::key_equals(json!({"key": "tool.ruff.line-length", "files": "pyproject.toml", "equals": 100}), Truth::True)]
#[case::key_of_several(json!({"key": ["tool.black", "tool.ruff"], "files": "pyproject.toml"}), Truth::True)]
#[case::key_equals_null(json!({"key": "name", "files": "package.json", "equals": null}), Truth::False)]
#[case::key_and_content_of_one_file(json!({"files": ["*.toml", "*.json"], "content": "private", "key": "tool.ruff"}), Truth::False)]
#[case::key_matches(json!({"key": "tool.ruff.select", "files": "pyproject.toml", "matches": "^E$"}), Truth::True)]
#[case::key_file_parses(json!({"key": ".", "files": "package.json"}), Truth::True)]
#[case::key_file_absent(json!({"key": ".", "files": "setup.cfg"}), Truth::False)]
#[case::s03_2_mapping_is_all(json!({"files": ["**/*.py"], "dep": "npm:acme"}), Truth::False)]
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

/// A Python package and an npm package of one repository.
const MEMBERS: &[(&str, &str)] = &[
    ("pyproject.toml", "[tool.uv.workspace]\nmembers = [\"packages/py\"]\n"),
    ("package.json", "{\"name\": \"root\", \"private\": true, \"workspaces\": [\"packages/js\"]}\n"),
    (
        "packages/py/pyproject.toml",
        "[project]\nname = \"acme\"\n\n[build-system]\nbuild-backend = \"hatchling.build\"\n",
    ),
    ("packages/js/package.json", "{\"name\": \"@acme/lib\", \"exports\": \"./index.js\"}\n"),
];

/// 03.37: a package of a monorepo is a library where the repository's own CI publishes it; a workflow in the package's
/// directory runs nowhere.
#[rstest]
#[case::python("packages/py", "python.library", ".github/workflows/release.yml", "run: uv publish\n")]
#[case::npm("packages/js", "js.library", ".github/workflows/release.yml", "run: npm publish --workspaces\n")]
#[case::changesets("packages/js", "js.library", ".changeset/config.json", "{}\n")]
fn publishing_is_looked_for_from_the_repository(
    #[case] dir: &str,
    #[case] fact: &str,
    #[case] file: &str,
    #[case] text: &str,
) {
    let library = |more: &[(&str, &str)]| truth_in(dir, json!({"facts": {fact: "yes"}}), &[MEMBERS, more].concat());
    assert_eq!(library(&[]), Truth::False);
    assert_eq!(library(&[(&format!("{dir}/{file}"), text)]), Truth::False);
    assert_eq!(library(&[(file, text)]), Truth::True);
}

/// 03.37: what `in: repository` is for: without it a condition looks in the unit's own files.
#[test]
fn a_member_sees_the_repositorys_files_only_with_in() {
    let files = [MEMBERS, &[(".github/workflows/release.yml", "run: uv publish\n")]].concat();
    let ci = json!({"files": [".github/workflows/*.yml"], "content": "uv publish"});
    let mut from_root = ci.clone();
    from_root["in"] = json!("repository");
    assert_eq!(truth_in("packages/py", ci, &files), Truth::False);
    assert_eq!(truth_in("packages/py", from_root, &files), Truth::True);
}

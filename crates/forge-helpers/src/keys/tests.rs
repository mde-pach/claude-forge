use std::collections::BTreeMap;

use forge_packs::keys::KeysTarget;

use super::*;

/// A tree in memory: the files now, the base copies of the changed ones.
struct Mem {
    now: BTreeMap<String, String>,
    base: BTreeMap<String, Option<String>>,
    changed: Vec<String>,
    all: bool,
}

impl Mem {
    fn new(base: &[(&str, &str)], now: &[(&str, &str)]) -> Mem {
        let b: BTreeMap<String, String> = base
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut n = b.clone();
        let mut changed = Vec::new();
        for (k, v) in now {
            n.insert(k.to_string(), v.to_string());
            changed.push(k.to_string());
        }
        Mem {
            base: changed
                .iter()
                .map(|c| (c.clone(), b.get(c).cloned()))
                .collect(),
            now: n,
            changed,
            all: false,
        }
    }
}

impl Tree for Mem {
    fn now(&self, p: &str) -> Option<String> {
        self.now.get(p).cloned()
    }
    fn base(&self, p: &str) -> Option<String> {
        match self.base.get(p) {
            Some(b) => b.clone(),
            None => self.now(p),
        }
    }
    fn changed(&self) -> &[String] {
        &self.changed
    }
    fn all(&self) -> bool {
        self.all
    }
    fn files(&self) -> Vec<String> {
        self.now.keys().cloned().collect()
    }
    fn workspaces(&self) -> Vec<String> {
        self.now
            .keys()
            .filter_map(|k| k.strip_suffix("/package.json"))
            .map(str::to_owned)
            .collect()
    }
}

fn target(yaml: &str) -> KeysTarget {
    let v = forge_packs::yaml::parse_strict(yaml).unwrap().value;
    serde_json::from_value(v).unwrap()
}

fn run(t: &str, tree: &Mem) -> Vec<String> {
    let t = target(t);
    validate(&t).unwrap();
    let places: Vec<Place> = t.files.iter().map(Place::of).collect();
    let out = check(
        &t,
        &places,
        &Run {
            tree,
            rule: "x/y",
            cooldown: 259_200,
        },
    );
    out.findings.iter().map(|f| f.agent_text()).collect()
}

#[test]
fn new_entries_of_a_list_and_of_a_text() {
    let t = r#"
files: [{file: "**/package.json"}]
absent: empty
assert:
  - {key: trustedDependencies, op: no-new-entries, says: "trustedDependencies adds {entry}"}
"#;
    let tree = Mem::new(
        &[("package.json", "{\"trustedDependencies\": [\"esbuild\"]}")],
        &[(
            "package.json",
            "{\n  \"trustedDependencies\": [\"esbuild\",\n  \"sharp\"]\n}",
        )],
    );
    assert_eq!(
        run(t, &tree),
        ["package.json:3 trustedDependencies adds sharp"]
    );
    let created = Mem::new(
        &[],
        &[("a/package.json", "{\"trustedDependencies\": [\"x\"]}")],
    );
    assert_eq!(
        run(t, &created),
        ["a/package.json:1 trustedDependencies adds x"]
    );
    let npmrc = r#"
files: [{file: .npmrc}]
absent: empty
assert:
  - {key: allow-scripts, op: no-new-entries, split: ",", says: "allow-scripts adds {entry}"}
"#;
    let tree = Mem::new(
        &[(".npmrc", "allow-scripts=canvas\n")],
        &[(".npmrc", "allow-scripts=canvas,sharp\n")],
    );
    assert_eq!(run(npmrc, &tree), [".npmrc:1 allow-scripts adds sharp"]);
}

#[test]
fn switched_values_levels_and_numbers() {
    let t = r#"
files: [{file: pnpm-workspace.yaml}]
absent: empty
assert:
  - {key: "allowBuilds.*", op: stays-off, value: true, says: "allowBuilds approves {1}"}
  - {key: strictDepBuilds, op: stays-off, value: false, says: "strictDepBuilds: false"}
"#;
    let tree = Mem::new(
        &[("pnpm-workspace.yaml", "allowBuilds:\n  core-js: false\n")],
        &[(
            "pnpm-workspace.yaml",
            "allowBuilds:\n  core-js: true\nstrictDepBuilds: false\n",
        )],
    );
    assert_eq!(
        run(t, &tree),
        [
            "pnpm-workspace.yaml:2 allowBuilds approves core-js",
            "pnpm-workspace.yaml:3 strictDepBuilds: false"
        ]
    );
    let levels = r#"
files: [{file: biome.json}]
assert:
  - key: "linter.rules.*.*"
    op: no-loosen
    levels: ["off", info, [warn, "on"], error]
    object_key: level
    inherit: true
    says: "linter.rules.{1}.{2} {before} -> {after}"
"#;
    let tree = Mem::new(
        &[(
            "biome.json",
            r#"{"linter":{"rules":{"a":{"x":"error","y":{"level":"warn"},"z":"error"}}}}"#,
        )],
        &[(
            "biome.json",
            r#"{"linter":{"rules":{"a":{"x":"warn","y":{"level":"error"}}}}}"#,
        )],
    );
    assert_eq!(
        run(levels, &tree),
        [
            "biome.json:1 linter.rules.a.x error -> warn",
            "biome.json:1 linter.rules.a.z error -> unset"
        ]
    );
    let group = Mem::new(
        &[("biome.json", r#"{"linter":{"rules":{"a":{"x":"error"}}}}"#)],
        &[("biome.json", r#"{"linter":{"rules":{"a":"error"}}}"#)],
    );
    assert!(run(levels, &group).is_empty());
    let numbers = r#"
files: [{file: pyproject.toml, table: tool.pytest}]
assert:
  - {key: timeout, op: no-loosen, stricter: lower, says: "{table}timeout {before} -> {after}"}
"#;
    let tree = Mem::new(
        &[("pyproject.toml", "[tool.pytest]\ntimeout = \"120\"\n")],
        &[("pyproject.toml", "[tool.pytest]\ntimeout = \"600\"\n")],
    );
    assert_eq!(
        run(numbers, &tree),
        ["pyproject.toml:2 tool.pytest.timeout 120 -> 600"]
    );
}

#[test]
fn removed_entries_and_moves() {
    let t = r#"
files: [{file: ".github/workflows/*.yml"}]
absent: empty
assert:
  - key: "jobs.*"
    op: no-removed-entries
    if: {key: "on", any: [push, pull_request]}
    says: "job {entry} was removed"
"#;
    let tree = Mem::new(
        &[(
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  lint: {}\n  test: {}\n",
        )],
        &[
            (".github/workflows/ci.yml", "on: push\njobs:\n  test: {}\n"),
            (
                ".github/workflows/x.yml",
                "on: [pull_request]\njobs:\n  other: {}\n",
            ),
        ],
    );
    assert_eq!(
        run(t, &tree),
        [".github/workflows/ci.yml job lint was removed"]
    );
    let moved = Mem::new(
        &[(
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  lint: {}\n  test: {}\n",
        )],
        &[
            (".github/workflows/ci.yml", "on: push\njobs:\n  test: {}\n"),
            (
                ".github/workflows/x.yml",
                "on: [pull_request]\njobs:\n  lint: {}\n",
            ),
        ],
    );
    assert!(run(t, &moved).is_empty());
    // a deleted workflow lost its jobs
    let mut deleted = Mem::new(
        &[(
            ".github/workflows/ci.yml",
            "on: [push]\njobs:\n  lint: {}\n",
        )],
        &[],
    );
    deleted.now.remove(".github/workflows/ci.yml");
    deleted.changed.push(".github/workflows/ci.yml".into());
    deleted.base.insert(
        ".github/workflows/ci.yml".into(),
        Some("on: [push]\njobs:\n  lint: {}\n".into()),
    );
    assert_eq!(
        run(t, &deleted),
        [".github/workflows/ci.yml job lint was removed"]
    );
}

#[test]
fn requirements_hold_the_change_to_what_it_broke() {
    let t = r#"
files: [{file: pnpm-workspace.yaml}]
assert:
  - {key: minimumReleaseAge, op: at-least, at_least: cooldown, unit: minutes, says: "{key} is {value}; set {want} ({duration})"}
  - file: package.json
    key: ["devEngines.packageManager[name=pnpm].version", packageManager]
    op: version-at-least
    version: "10.16.0"
    pattern: '^(?:pnpm@)?([^a-z+][^+]*)'
    says: "pnpm is {pins}"
"#;
    let weak = Mem::new(
        &[("pnpm-workspace.yaml", "minimumReleaseAge: 4320\n")],
        &[("pnpm-workspace.yaml", "minimumReleaseAge: 60\n")],
    );
    assert_eq!(
        run(t, &weak),
        ["pnpm-workspace.yaml:1 minimumReleaseAge is 60; set 4320 (3 days)"]
    );
    let already = Mem::new(
        &[("pnpm-workspace.yaml", "minimumReleaseAge: 60\n")],
        &[("pnpm-workspace.yaml", "minimumReleaseAge: 60\nx: 1\n")],
    );
    assert!(run(t, &already).is_empty());
    let created = Mem::new(
        &[],
        &[
            ("pnpm-workspace.yaml", "minimumReleaseAge: 10080\n"),
            ("package.json", "{\"packageManager\": \"pnpm@9.15.0+sha\"}"),
        ],
    );
    assert_eq!(run(t, &created), ["package.json:1 pnpm is 9.15.0"]);
    let durations = r#"
files: [{file: uv.toml, always: true}, {file: pyproject.toml, table: tool.uv, always: true}]
pick: first
assert:
  - {key: exclude-newer, op: at-least, durations: true, says: "{key} is {value}"}
  - {key: required-version, op: version-at-least, version: "0.9.17", required: true, pattern: '^\s*(?:>=|==|~=|>)\s*([0-9][0-9.]*)', says: "{key} is {value}"}
"#;
    let ok = Mem::new(
        &[],
        &[(
            "uv.toml",
            "exclude-newer = \"P1W\"\nrequired-version = \">=0.10\"\n",
        )],
    );
    assert!(run(durations, &ok).is_empty());
    let missing = Mem::new(&[], &[("pyproject.toml", "[project]\nname = \"x\"\n")]);
    assert_eq!(
        run(durations, &missing),
        [
            "pyproject.toml tool.uv.exclude-newer is unset",
            "pyproject.toml tool.uv.required-version is unset"
        ]
    );
}

#[test]
fn satisfies_and_same_major() {
    let t = r#"
files: [{file: .nvmrc, format: text}, {file: .node-version, format: text}]
pick: first
assert:
  - key: "."
    op: satisfies
    of: {file: package.json, key: [engines.node, "devEngines.runtime[name=node].version"]}
    says: "{file} ({value}) does not satisfy package.json {range_key} \"{range}\""
"#;
    let tree = Mem::new(
        &[("package.json", "{\"engines\": {\"node\": \">=22.12\"}}")],
        &[(".nvmrc", "20\n")],
    );
    assert_eq!(
        run(t, &tree),
        [".nvmrc .nvmrc (20) does not satisfy package.json engines.node \">=22.12\""]
    );
    let ok = Mem::new(
        &[("package.json", "{\"engines\": {\"node\": \">=22.12 <25\"}}")],
        &[(".nvmrc", "22\n")],
    );
    assert!(run(t, &ok).is_empty());
    let other = Mem::new(
        &[(".nvmrc", "v22.11.0\n")],
        &[(
            "package.json",
            "{\"devEngines\": {\"runtime\": {\"name\": \"node\", \"version\": \"^24\"}}}",
        )],
    );
    assert_eq!(
        run(t, &other),
        [
            "package.json .nvmrc (v22.11.0) does not satisfy package.json devEngines.runtime.version \"^24\""
        ]
    );
    let m = r#"
files: [{file: "**/package.json"}]
assert:
  - key: "{dependencies,devDependencies}.express"
    op: same-major
    with: ["{dependencies,devDependencies}.\"@types/express\""]
    says: "{with} \"{with_value}\" (major {with_major}) vs {name} \"{value}\" (major {major})"
"#;
    let tree = Mem::new(
        &[],
        &[(
            "package.json",
            "{\"dependencies\": {\"express\": \"^5.1.0\"}, \"devDependencies\": {\"@types/express\": \"^4.17.21\"}}",
        )],
    );
    assert_eq!(
        run(m, &tree),
        ["package.json:1 @types/express \"^4.17.21\" (major 4) vs express \"^5.1.0\" (major 5)"]
    );
}

#[test]
fn coverage_and_patterns() {
    let t = r#"
files: [{file: "**/ruff.toml"}]
assert:
  - {key: "lint.select|select", op: coverage-by-prefix, by: ["lint.select|select", "lint.extend-select|extend-select"], all: ALL, says: "{table}lint.select no longer selects {entry}"}
"#;
    let tree = Mem::new(
        &[("ruff.toml", "[lint]\nselect = [\"E\", \"F401\", \"B\"]\n")],
        &[("ruff.toml", "[lint]\nselect = [\"E\", \"F\"]\n")],
    );
    assert_eq!(
        run(t, &tree),
        ["ruff.toml:2 lint.select no longer selects B"]
    );
    let s = r#"
files: [{file: package.json}]
assert:
  - {key: "scripts./(?i)test|lint/", op: no-new-entries, patterns: ['--passWithNoTests\b', '--max-warnings[= ]\d+'], says: "scripts.{1} adds {entry}"}
  - {key: "scripts./(?i)test|lint/", op: no-removed-entries, says: "scripts.{1} removed"}
"#;
    let tree = Mem::new(
        &[(
            "package.json",
            "{\"scripts\": {\"test\": \"vitest run\", \"lint\": \"biome\"}}",
        )],
        &[(
            "package.json",
            "{\"scripts\": {\"test\": \"vitest run --passWithNoTests\"}}",
        )],
    );
    assert_eq!(
        run(s, &tree),
        [
            "package.json:1 scripts.test adds --passWithNoTests",
            "package.json scripts.lint removed"
        ]
    );
}

#[test]
fn durations_and_versions() {
    assert_eq!(duration_seconds("7 days"), Some(604_800.0));
    assert_eq!(duration_seconds("P1W"), Some(604_800.0));
    assert_eq!(duration_seconds("3d"), Some(259_200.0));
    assert_eq!(duration_seconds("2026-01-01"), None);
    assert!(version_ge("0.10", "0.9.17"));
    assert!(!version_ge("0.9.2", "0.9.17"));
    assert_eq!(duration_words(259_200), "3 days");
    assert_eq!(duration_words(3600), "1 hour");
    for (s, want) in [
        ("^4.17.1", Some(4)),
        ("~4.1", Some(4)),
        ("4.x", Some(4)),
        (">=4 <6", Some(4)),
        ("5 || 4", Some(4)),
        ("v5.1.0", Some(5)),
        ("*", None),
        ("workspace:*", None),
        ("<5", None),
        ("4 || latest", None),
    ] {
        assert_eq!(lowest_major(s), want, "{s}");
    }
}

#[test]
fn a_level_unset_stands_at_its_default() {
    let t = r#"
files: [{file: biome.json}]
assert:
  - {key: linter.rules.preset, op: no-loosen, levels: [none, recommended, all], unset: recommended, says: "preset {before} -> {after}"}
"#;
    let lowered = Mem::new(
        &[(
            "biome.json",
            r#"{"linter":{"rules":{"preset":"recommended"}}}"#,
        )],
        &[("biome.json", r#"{"linter":{"rules":{"preset":"none"}}}"#)],
    );
    assert_eq!(
        run(t, &lowered),
        ["biome.json:1 preset recommended -> none"]
    );
    let raised = Mem::new(
        &[("biome.json", r#"{"linter":{"rules":{"recommended":true}}}"#)],
        &[("biome.json", r#"{"linter":{"rules":{"preset":"all"}}}"#)],
    );
    assert!(run(t, &raised).is_empty());
}

#[test]
fn matching_keeps_the_entry_or_its_group() {
    let t = r#"
files: [{file: pytest.ini, table: pytest}]
assert:
  - {key: filterwarnings, op: no-removed-entries, split: lines, ignore_space: true, matching: '^error', says: "{entry}"}
  - {key: addopts, op: no-new-entries, split: words, matching: '^--allow-hosts=(.*)$', each: ",", says: "{entry}"}
"#;
    let tree = Mem::new(
        &[(
            "pytest.ini",
            "[pytest]\naddopts = --allow-hosts=a\nfilterwarnings =\n    error::X\n    ignore::Y\n",
        )],
        &[(
            "pytest.ini",
            "[pytest]\naddopts = --allow-hosts=a,b\nfilterwarnings =\n    ignore::Y\n",
        )],
    );
    assert_eq!(run(t, &tree), ["pytest.ini error::X", "pytest.ini:2 b"]);
}

#[test]
fn in_set_holds_entries_to_names_read_elsewhere() {
    let catalog = r#"
files: [{file: "**/package.json"}]
assert:
  - key: "{dependencies,devDependencies}.*"
    op: in-set
    set:
      file: pnpm-workspace.yaml
      unless: {key: catalogMode, any: [strict]}
      keys:
        - {key: "catalog.*", as: "catalog:"}
        - {key: "catalogs.default.*", as: "catalog:"}
        - {key: "catalogs.*.*", as: "catalog:{1}"}
    allowed: '^(catalog|workspace):'
    says: "{2} is in the pnpm catalog: use \"{set}\" instead of \"{value}\""
"#;
    let ws = "catalog:\n  react: ^19.2.0\ncatalogs:\n  test:\n    vitest: 4.0.0\n";
    let pkg = |deps: &str| format!("{{\n  \"name\": \"ui\",\n  \"dependencies\": {{{deps}}}\n}}\n");
    let tree = Mem::new(
        &[
            ("pnpm-workspace.yaml", ws),
            ("a/package.json", &pkg("\"react\": \"^19.1.0\"")),
        ],
        &[(
            "a/package.json",
            &pkg(
                "\"react\": \"^19.1.0\", \"vitest\": \"4.0.0\", \"zod\": \"^4\", \"left\": \"catalog:\"",
            ),
        )],
    );
    // react was there at the base: not the change's
    assert_eq!(
        run(catalog, &tree),
        [
            "a/package.json:3 vitest is in the pnpm catalog: use \"catalog:test\" instead of \"4.0.0\""
        ]
    );
    let changed = Mem::new(
        &[
            ("pnpm-workspace.yaml", ws),
            ("a/package.json", &pkg("\"react\": \"^19.1.0\"")),
        ],
        &[("a/package.json", &pkg("\"react\": \"^19.2.0\""))],
    );
    assert_eq!(
        run(catalog, &changed),
        ["a/package.json:3 react is in the pnpm catalog: use \"catalog:\" instead of \"^19.2.0\""]
    );
    let strict = format!("catalogMode: strict\n{ws}");
    let tree = Mem::new(
        &[("pnpm-workspace.yaml", &strict)],
        &[("a/package.json", &pkg("\"react\": \"^19.1.0\""))],
    );
    assert!(run(catalog, &tree).is_empty());
    // the set read in each workspace package: their names
    let ws = r#"
files: [{file: "**/package.json"}]
assert:
  - key: "dependencies.*"
    op: in-set
    set: {file: package.json, workspaces: true, keys: [{key: name, as: "workspace:^"}]}
    allowed: ':|^\*$'
    says: "{1} is a package of this workspace: depend on it as \"{set}\""
"#;
    let tree = Mem::new(
        &[("libs/ui/package.json", "{\"name\": \"@acme/ui\"}\n")],
        &[(
            "apps/web/package.json",
            "{\"name\": \"web\", \"dependencies\": {\"@acme/ui\": \"^1.0.0\", \"web\": \"workspace:*\"}}\n",
        )],
    );
    assert_eq!(
        run(ws, &tree),
        [
            "apps/web/package.json:1 @acme/ui is a package of this workspace: depend on it as \"workspace:^\""
        ]
    );
}

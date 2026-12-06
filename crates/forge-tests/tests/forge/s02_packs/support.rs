//! Helpers shared by the modules of chapters 02–05 (packs, conditions, rules, norms/capabilities/setups). They only
//! compose the fixture layer (`forge_tests`): small packs, one Forge call, and lookups in its JSON.

use forge_tests::{Pack, Project, Run, Value, json};

// ----- small packs -----

/// A grep rule flagging each line holding `MARK` in a `.txt` file: where its findings are shows where its pack (and
/// the rule) is active.
pub(crate) fn marker_rule() -> Value {
    grep_rule("No MARK left in text files.", "MARK", &["**/*.txt"], "MARK\n")
}

/// A pack `id` holding the rule `marker` ([`marker_rule`]).
pub(crate) fn marked(id: &str) -> Pack {
    Pack::new(id).rule("marker", marker_rule())
}

/// A grep rule: `description`, `pattern` over `files`, one `match` case `sample` and one `no_match` case, both
/// written at a path filled from the shortest glob of `files` ([`grep_rule_at`] for a scope of roles only).
pub(crate) fn grep_rule(description: &str, pattern: &str, files: &[&str], sample: &str) -> Value {
    let path = files
        .iter()
        .filter(|f| !f.starts_with('@') && !f.starts_with('!'))
        .map(|g| filled(g))
        .min_by_key(String::len)
        .unwrap_or_else(|| panic!("no glob in {files:?}: give the case's path with grep_rule_at"));
    grep_rule_at(description, pattern, files, &path, sample)
}

/// [`grep_rule`] with its cases written at `path`, a path `files` holds.
pub(crate) fn grep_rule_at(description: &str, pattern: &str, files: &[&str], path: &str, sample: &str) -> Value {
    json!({
        "description": description,
        "scope": {"files": files},
        "enforce": [{"grep": {"pattern": pattern}}],
        "tests": {"match": [{"files": {path: sample}}], "no_match": [{"files": {path: "nothing to see\n"}}]},
    })
}

/// A path the glob `glob` matches: its leading `/` dropped, `**/` dropped, and `**`, `*` and `?` filled.
fn filled(glob: &str) -> String {
    glob.trim_start_matches('/').replace("**/", "").replace("**", "a").replace(['*', '?'], "a")
}

/// A capability delivered on demand, with one statement.
pub(crate) fn capability(description: &str, text: &str) -> Value {
    json!({
        "description": description,
        "relevant": ["The task asks for this procedure."],
        "deliver": "on-demand",
        "text": text,
    })
}

/// A policy denying `rm -rf` with `reason`, with its tests.
pub(crate) fn deny_policy(description: &str) -> Value {
    json!({
        "description": description,
        "guards": [{"decision": "deny", "command": {"name": ["rm"], "flags_any": ["-r", "-rf", "--recursive"]}}],
        "tests": {"match": ["rm -rf build"], "no_match": ["rm build/a.txt"]},
    })
}

/// The role whose files an [`ignore_setup`] keeps one root `.gitignore` for: every file. A pack (or the project)
/// using one defines it with [`any_file_role`].
pub(crate) const ANY_FILE: &str = "any-file";

/// [`ANY_FILE`]'s role file.
pub(crate) fn any_file_role() -> Value {
    json!({"description": "Every file.", "files": ["**"]})
}

/// An `ignore` action adding `pattern` to the root `.gitignore` under `# test`, for the files of [`ANY_FILE`].
pub(crate) fn gitignore(pattern: &str) -> Value {
    json!({
        "ignore": {"per": {"role": ANY_FILE, "file": [".gitignore"]}, "header": "# test", "patterns": [pattern]},
        "what": format!("ignore {pattern}"),
    })
}

/// A setup adding one line to `.gitignore` under a header ([`gitignore`]).
pub(crate) fn ignore_setup(title: &str, pattern: &str) -> Value {
    json!({"title": title, "actions": [gitignore(pattern)]})
}

/// A pack whose `ecosystem.yaml` makes each directory holding `unit.toml` a workspace package (chapter 03, Units).
pub(crate) fn units_pack() -> Pack {
    Pack::new("units").ecosystem(json!({"workspaces": {"packages": ["unit.toml"]}}))
}

/// Makes `dir` a unit (with [`units_pack`] loaded): writes `<dir>/unit.toml`.
pub(crate) fn unit(p: &Project, dir: &str) {
    p.file(&format!("{dir}/unit.toml"), "");
}

// ----- runs -----

/// `forge check --json` (the full report), which must run (exit 0 or 1).
#[track_caller]
pub(crate) fn check(p: &Project) -> Run {
    checked(p.forge(["check", "--json"]))
}

/// `forge check --changed --json` (the commit check on what is staged), which must run.
#[track_caller]
pub(crate) fn check_changed(p: &Project) -> Run {
    checked(p.forge(["check", "--changed", "--json"]))
}

#[track_caller]
fn checked(run: Run) -> Run {
    assert!(matches!(run.code, 0 | 1), "the check did not run\n{run:?}");
    run
}

/// The sorted paths of `rule`'s findings.
#[track_caller]
pub(crate) fn finding_paths(run: &Run, rule: &str) -> Vec<String> {
    let mut paths: Vec<String> =
        run.findings_of(rule).iter().map(|f| f["path"].as_str().unwrap_or_default().to_string()).collect();
    paths.sort();
    paths
}

/// The messages of `rule`'s findings, in report order.
#[track_caller]
pub(crate) fn finding_messages(run: &Run, rule: &str) -> Vec<String> {
    run.findings_of(rule).iter().map(|f| f["message"].as_str().unwrap_or_default().to_string()).collect()
}

// ----- validation -----

/// `forge pack validate --json` (02.61): one JSON object per issue.
pub(crate) fn validate(p: &Project) -> Run {
    p.forge(["pack", "validate", "--json"])
}

/// The issues of severity `error` (load issues) of a `pack validate --json` run.
#[track_caller]
pub(crate) fn load_issues(run: &Run) -> Vec<Value> {
    run.json_lines().into_iter().filter(|i| i["severity"] == "error").collect()
}

/// Asserts loading is refused with a load issue in a file whose path contains `file`, at a JSON pointer starting with
/// `pointer` (02.52, 02.61); returns that issue.
#[track_caller]
pub(crate) fn assert_rejected(p: &Project, file: &str, pointer: &str) -> Value {
    let run = validate(p);
    run.exit(1);
    let issues = load_issues(&run);
    issues
        .iter()
        .find(|i| {
            i["file"].as_str().is_some_and(|f| f.contains(file))
                && i["pointer"].as_str().is_some_and(|ptr| ptr.starts_with(pointer))
        })
        .cloned()
        .unwrap_or_else(|| panic!("no load issue in {file} at {pointer}\n{run:?}"))
}

/// Asserts loading is refused with a load issue whose message contains `text`.
#[track_caller]
pub(crate) fn assert_rejected_saying(p: &Project, text: &str) -> Value {
    let run = validate(p);
    run.exit(1);
    load_issues(&run)
        .into_iter()
        .find(|i| i["message"].as_str().is_some_and(|m| m.contains(text)))
        .unwrap_or_else(|| panic!("no load issue saying {text:?}\n{run:?}"))
}

// ----- the report -----

/// `forge status --json` (11.18).
#[track_caller]
pub(crate) fn status(p: &Project) -> Value {
    p.status_json()
}

/// `forge status` as text, which must exit 0 (11.20).
#[track_caller]
pub(crate) fn status_text(p: &Project) -> String {
    let run = p.forge(["status"]);
    run.success();
    run.stdout
}

/// `forge explain <id> --json`, which must exit 0.
#[track_caller]
pub(crate) fn explain(p: &Project, id: &str) -> Value {
    let run = p.forge(["explain", id, "--json"]);
    run.success();
    run.json()
}

/// The entry of `id` in a report section: an array of objects with `id`, or a map keyed by id.
pub(crate) fn entry<'a>(section: &'a Value, id: &str) -> Option<&'a Value> {
    match section {
        Value::Array(items) => items.iter().find(|e| e["id"] == id || e.as_str() == Some(id)),
        Value::Object(map) => map.get(id),
        _ => None,
    }
}

/// Asserts `section` of `forge status --json` has an entry for `id`; returns it.
#[track_caller]
pub(crate) fn status_entry(p: &Project, section: &str, id: &str) -> Value {
    let report = status(p);
    entry(&report[section], id).cloned().unwrap_or_else(|| panic!("no {id} in the {section} section:\n{report:#}"))
}

/// The whole JSON value as one string, for "somewhere it says" assertions on report entries whose exact layout the
/// spec leaves open.
pub(crate) fn text_of(value: &Value) -> String {
    value.to_string()
}

/// Whether the packs section of `forge status --json` lists `id` as active (an inactive pack is listed with `why`
/// or `active: false`).
#[track_caller]
pub(crate) fn pack_active(report: &Value, id: &str) -> bool {
    entry(&report["packs"], id).is_some_and(|e| e.get("active") != Some(&json!(false)) && e.get("why").is_none())
}

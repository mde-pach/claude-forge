//! The test items and projects several spec chapters share: small packs (a marker rule, a capability, a deny policy,
//! a setup, units), the TODO rule projects of the session chapters, the bundled tool pins, the texts the spec fixes
//! and readers of the settings Forge writes. A chapter's own setup stays in its module.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::files::{files_below, find_named};
use crate::gg::{file_case, run_rule, unavailable};
use crate::pack::Pack;
use crate::project::Project;
use crate::{paths, report};

// ----- small packs (chapters 02–05) -----

/// A grep rule flagging each line holding `MARK` in a `.txt` file: where its findings are shows where its pack (and
/// the rule) is active.
pub fn marker_rule() -> Value {
    grep_rule_in("No MARK left in text files.", "MARK", &["**/*.txt"], "MARK\n")
}

/// A pack `id` whose `when` is `condition`, holding the rule `marker` (`MARK` in `.txt` files).
pub fn marked_when(id: &str, condition: Value) -> Pack {
    Pack::new(id).when(condition).rule("marker", marker_rule())
}

/// A pack declaring two facts: `acme.mode`, a machine fact (`on` where `ACME_MODE` is set, else `off`), and
/// `acme.kind`, a repo fact (`a` where `a.flag` exists, else `b` where `b.flag` does, else `none`).
pub fn facts_pack() -> Pack {
    Pack::new("facts").ecosystem(json!({
        "facts": {
            "acme.mode": "off",
            "acme.kind": "none",
        },
        "signals": {
            "acme.mode": [{"rank": 10, "value": "on", "when": {"env": {"ACME_MODE": "."}}}],
            "acme.kind": [
                {"rank": 10, "value": "a", "when": {"files": ["a.flag"]}},
                {"rank": 20, "value": "b", "when": {"files": ["b.flag"]}},
            ],
        },
    }))
}

/// The form of a requirement: a name, then what it asks of it.
pub const REQUIREMENT: &str = r"^(?P<name>[A-Za-z0-9][A-Za-z0-9._-]*)\s*(?P<version>[^;]*)";

/// A never-active pack whose `ecosystem.yaml` (read anyway, 02.39) declares the ecosystem `acmedeps`: dependencies
/// in `deps.toml` (`deps = [...]`, rank 10) and `extra.toml` (rank 20), its manager `acmepm`'s locks `deps.lock` and
/// `other.lock` of `[[package]]` tables, and a unit per directory holding `deps.toml`; its code is python's,
/// which a project pack may name (02.44). `extra` is merged over the
/// ecosystem file (`signals`, `managers`, ...).
pub fn deps_ecosystem(extra: Value) -> Pack {
    let requirements = json!({"key": "deps.*", "lines": REQUIREMENT});
    let locked = json!({"key": "package.*"});
    let eco = json!({
        "ecosystems": {"acmedeps": {"code": "python", "manager": "acmedeps.pm"}},
        "facts": {"acmedeps.pm": "acmepm"},
        "dependencies": [
            {"rank": 10, "name": "acme-deps", "ecosystem": "acmedeps", "files": "deps.toml",
             "read": requirements},
            {"rank": 20, "name": "acme-extra", "ecosystem": "acmedeps", "files": "extra.toml",
             "read": requirements},
        ],
        "managers": {"acmepm": {
            "ecosystem": "acmedeps",
            "says": "This project uses acmepm.",
            "manifest": "deps.toml",
            "locks": [
                {"file": "deps.lock", "made_by": "acmepm lock", "read": locked},
                {"file": "other.lock", "read": locked},
            ],
        }},
        "workspaces": {"units": ["deps.toml"]},
    });
    Pack::new("acmedeps")
        .when(json!({"files": ["never.flag"]}))
        .ecosystem(crate::merge(eco, extra))
        .data("config-formats", json!({"*.lock": "toml"}))
}

/// A pack `id` holding the rule `marker` ([`marker_rule`]).
pub fn marked(id: &str) -> Pack {
    Pack::new(id).rule("marker", marker_rule())
}

/// A pack `id` holding the rule `marker` ([`marker_rule`]) with `fields` set on it.
pub fn marked_with(id: &str, fields: Value) -> Pack {
    Pack::new(id).rule("marker", crate::merge(marker_rule(), fields))
}

/// A grep rule: `description`, `pattern` over `files`, one `match` case `sample` and one `no_match` case, both
/// written at a path filled from the shortest glob of `files` ([`grep_rule_at`] for a scope of roles only).
pub fn grep_rule_in(description: &str, pattern: &str, files: &[&str], sample: &str) -> Value {
    let path = files
        .iter()
        .filter(|f| !f.starts_with('@') && !f.starts_with('!'))
        .map(|g| filled(g))
        .min_by_key(String::len)
        .unwrap_or_else(|| panic!("no glob in {files:?}: give the case's path with grep_rule_at"));
    grep_rule_at(description, pattern, files, &path, sample)
}

/// [`grep_rule_in`] with its cases written at `path`, a path `files` holds.
pub fn grep_rule_at(description: &str, pattern: &str, files: &[&str], path: &str, sample: &str) -> Value {
    json!({
        "description": description,
        "scope": {"files": files},
        "enforce": [{"grep": pattern}],
        "tests": {"match": [file_case(path, sample)], "no_match": [file_case(path, "nothing to see\n")]},
    })
}

/// A path the glob `glob` matches: its leading `/` dropped, `**/` dropped, and `**`, `*` and `?` filled.
fn filled(glob: &str) -> String {
    glob.trim_start_matches('/').replace("**/", "").replace("**", "a").replace(['*', '?'], "a")
}

/// A capability delivered on demand, with one statement.
pub fn capability(description: &str, text: &str) -> Value {
    json!({
        "description": description,
        "relevant": ["The task asks for this procedure."],
        "deliver": "on-demand",
        "text": text,
    })
}

/// The role whose files an [`ignore_setup`] keeps one root `.gitignore` for: every file. A pack (or the project)
/// using one defines it with [`any_file_role`].
pub const ANY_FILE: &str = "any-file";

/// [`ANY_FILE`]'s role file.
pub fn any_file_role() -> Value {
    json!({"description": "Every file.", "files": ["**"]})
}

/// A `lines` action adding `pattern` to the root `.gitignore` under `# test`, for the files of [`ANY_FILE`].
pub fn gitignore(pattern: &str) -> Value {
    json!({
        "lines": {"each": format!("@{ANY_FILE}"), "file": ".gitignore", "add": ["# test", pattern]},
        "what": format!("ignore {pattern}"),
    })
}

/// A setup adding one line to `.gitignore` under a header ([`gitignore`]).
pub fn ignore_setup(title: &str, pattern: &str) -> Value {
    json!({"label": title, "actions": [gitignore(pattern)]})
}

/// A pack whose `ecosystem.yaml` makes each directory holding `unit.toml` a workspace package (chapter 03, Units).
pub fn units_pack() -> Pack {
    Pack::new("units").ecosystem(json!({"workspaces": {"units": ["unit.toml"]}}))
}

/// Makes `dir` a unit (with [`units_pack`] loaded): writes `<dir>/unit.toml`.
pub fn unit(p: &Project, dir: &str) {
    p.file(&format!("{dir}/unit.toml"), "");
}

// ----- the status report -----

/// Asserts `section` of `forge status --json` (a key, or a dotted path such as `capabilities.active`) has an entry for
/// `id`; returns it.
#[track_caller]
pub fn status_entry(p: &Project, section: &str, id: &str) -> Value {
    let status = p.status_json();
    status
        .pointer(&format!("/{}", section.replace('.', "/")))
        .and_then(|entries| report::entry(entries, id))
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in the {section} section:\n{status:#}"))
}

/// Whether the packs section of `forge status --json` lists `id` as active (an inactive pack is listed with `why`
/// or `active: false`).
pub fn pack_active(status: &Value, id: &str) -> bool {
    report::entry(&status["packs"], id)
        .is_some_and(|e| e.get("active") != Some(&json!(false)) && e.get("why").is_none())
}

// ----- the bundled tools (chapters 05–08) -----

/// The rule id the `gg` rules ([`crate::gg`]) get in pack `t`.
pub const RULE: &str = "t/no-todo";

/// `forge pack dump` (11.38) where no project pack is: the bundled packs, each item with its file's fields. Read
/// once per test process.
fn bundled_packs() -> &'static serde_json::Map<String, Value> {
    static DUMP: OnceLock<Value> = OnceLock::new();
    let dump = DUMP.get_or_init(|| Project::new().forge(["pack", "dump"]).json());
    dump["packs"].as_object().expect("the dump's packs")
}

/// The fields of the bundled tool `id`, as its file holds them.
pub fn bundled_tool(id: &str) -> Value {
    let tool = bundled_packs().values().find_map(|pack| pack["tools"].get(id));
    tool.map(|t| t["value"].clone()).unwrap_or_else(|| panic!("no bundled tool {id}"))
}

/// The bundled tool `id` without what only a bundled one may say (its pin and its servers), nor its operations' `served`
/// (which name them): what a project pack may hold to replace it.
pub fn bundled_for_a_project(id: &str) -> Value {
    let mut tool = bundled_tool(id);
    let fields = tool.as_object_mut().expect("a tool is a map");
    for bundled_only in ["pin", "on_path", "installer", "language_server", "mcp"] {
        fields.remove(bundled_only);
    }
    if let Some(operations) = fields.get_mut("operations").and_then(Value::as_object_mut) {
        // one that only the server answers goes with it
        operations.retain(|_, op| {
            op.as_object_mut().is_none_or(|op| op.remove("served").is_none() || op.contains_key("args"))
        });
    }
    tool
}

/// The pin (`pin.version`) of the bundled tool `id`.
pub fn bundled_pin(id: &str) -> String {
    let tool = bundled_tool(id);
    tool["pin"]["version"].as_str().unwrap_or_else(|| panic!("{id} has no pin.version")).to_owned()
}

/// `forge.yaml`'s `packs.remove` of every bundled pack (07.7): only the test's own packs are active.
pub fn bundled_off() -> String {
    let top: Vec<&str> = bundled_packs().keys().map(String::as_str).filter(|id| !id.contains('/')).collect();
    format!("packs:\n  remove: [{}]\n", top.join(", "))
}

/// The executable `exe` of the pin `<tool>/<version>` in Forge's tool cache (the read-only one, then the shared one).
pub(crate) fn cached_pin(tool: &str, version: &str, exe: &str) -> Option<PathBuf> {
    let roots = paths::readonly_tool_cache().into_iter().chain([paths::shared_cache_root()]);
    roots.into_iter().find_map(|root| find_named(&root.join("tools").join(tool).join(version), exe))
}

/// The installed pin `<tool>/<version>` in the shared cache (or the read-only one), installing it first through a
/// throwaway project's `forge check` when absent. Returns its executable named `exe`.
pub fn installed_pin(tool: &str, version: &str, exe: &str, install: impl Fn() -> Project) -> PathBuf {
    if let Some(found) = cached_pin(tool, version, exe) {
        return found;
    }
    install().check_all();
    cached_pin(tool, version, exe).unwrap_or_else(|| panic!("{tool} {version} was not installed in the shared cache"))
}

/// Links `target` as `<sandbox>/<dir>/<name>` and puts that directory first on the project's `PATH`.
pub fn on_path(p: &Project, dir: &str, name: &str, target: &Path) -> PathBuf {
    let bin = p.sandbox().join(dir);
    fs::create_dir_all(&bin).expect("test setup");
    let link = bin.join(name);
    std::os::unix::fs::symlink(target, &link).expect("test setup");
    p.prepend_path(&bin);
    link
}

// ----- rules, policies and roles by their part (chapters 02–04) -----

/// `rule` without its field `key`.
pub fn drop_field(rule: &mut Value, key: &str) {
    let fields = rule.as_object_mut().expect("a rule is a mapping");
    assert!(fields.remove(key).is_some(), "the rule has no {key}");
}

/// Appends an enforcement entry to `rule`'s `enforce`.
pub fn push_enforce(rule: &mut Value, entry: Value) {
    rule["enforce"].as_array_mut().expect("a rule's enforcements").push(entry);
}

/// A rule: `description`, the one `enforce` entry, and a `match` case `sample` (04.82) written at `src/a.txt` (in
/// the rule's scope, also where a test narrows it to `src/**`).
pub fn rule_with(description: &str, enforce: Value, sample: &str) -> Value {
    json!({
        "description": description,
        "enforce": [enforce],
        "tests": {"match": [{"files": {"src/a.txt": sample}}]},
    })
}

/// A rule with one `files` enforcement and a `match` fixture case.
pub fn files_rule(description: &str, entry: Value) -> Value {
    json!({
        "description": description,
        "enforce": [entry],
        "tests": {"match": [{"head": {"a.txt": "one\n"}, "files": {"a.txt": "two\n"}}]},
    })
}

/// A rule over `.txt` files with these entries.
pub fn entry_rule(description: &str, enforce: Value) -> Value {
    json!({
        "description": description,
        "scope": {"files": ["**/*.txt"]},
        "enforce": enforce,
        "tests": {"match": [{"files": {"a.txt": "MARK\n"}}]},
    })
}

/// An `ast-grep` rule on python finding `print(…)` calls, with `extra` merged into the entry.
pub fn print_rule(extra: Value) -> Value {
    let mut entry = crate::merge(json!({"ast-grep": {}}), extra);
    let search = crate::merge(json!({"rule": {"pattern": "print($$$A)"}}), entry["ast-grep"].take());
    entry["ast-grep"] = search;
    json!({
        "description": "No print calls.",
        "scope": {"language": "python"},
        "enforce": [entry],
        "tests": {"match": [{"files": {"app.py": "print(1)\n"}}], "no_match": [{"files": {"app.py": "log(1)\n"}}]},
    })
}

/// The shell command replacing `MARK` by `done` in `{files}`.
pub const SED_FIX: &str = "for f in {files}; do sed 's/MARK/done/' \"$f\" > \"$f.tmp\" && mv \"$f.tmp\" \"$f\"; done";

/// A marker rule (`MARK` in `.txt` files) that replaces `ids`.
pub fn replacing(ids: &[&str]) -> Value {
    let mut rule = grep_rule_in("No STRICT-MARK in text files.", "MARK", &["**/*.txt"], "MARK\n");
    rule["replaces"] = json!(ids);
    rule
}

/// A rule whose `run` enforcement calls the bundled `check` extension `docker-nonroot` (declared by `docker`).
pub fn nonroot_rule() -> Value {
    json!({
        "description": "Images run as a non-root user.",
        "scope": {"files": ["**/Dockerfile"]},
        "enforce": [{"run": "forge/docker-nonroot", "phase": "lint"}],
        "tests": {"match": [{"files": {"Dockerfile": "FROM alpine:3.20\n"}}]},
    })
}

/// A policy with one entry deciding `decision` on `command`, as a policy writes it, its description `description`; its
/// match case is the command line `case`, and `true` its no-match one.
pub fn guard(description: &str, decision: &str, command: impl Into<Value>, case: &str) -> Value {
    json!({
        "description": description,
        decision: command.into(),
        "tests": {"match": [case], "no_match": ["true"]},
    })
}

/// The policy every test of the reading of a line uses: deny `deploy prod` (a command no pack models).
pub fn deploy_guard() -> Value {
    guard(
        "Production is deployed by the release pipeline, never from a session.",
        "deny",
        "deploy ** prod",
        "deploy prod",
    )
}

/// A policy whose one entry is decided by `decider`, with the match case `case`.
pub fn decider_policy(description: &str, decision: &str, decider: &str, case: &str) -> Value {
    json!({
        "description": description,
        decision: {"run": format!("forge/{decider}")},
        "tests": {"match": [case], "no_match": ["true"]},
    })
}

/// A role `name` with `fields` over the description.
pub fn role(fields: Value) -> Value {
    crate::merge(json!({"description": "Some files."}), fields)
}

// ----- the TODO pack and applied projects (chapters 09–12) -----

/// 09.46, 11.30.
pub const BY_HAND: &str =
    "This project's checks run by themselves after each edit and when you stop; they are not run by hand.";
/// 10.5.
pub const STOPPED: &str = "forge: stopped. Re-run with --force to overwrite, or move the files away.";
/// 10.7.
pub const RERUN_YES: &str = "Re-run with --yes to confirm non-interactively.";

/// A rule finding every line holding `TODO`: `<path>:<line> No TODO left in code.`
pub const TODO_RULE: &str = r#"
description: No TODO left in code.
enforce:
  - grep: "TODO"
tests:
  match: [{files: {app.py: "x = 1  # TODO\n"}}]
  no_match: [{files: {app.py: "x = 1\n"}}]
"#;
/// The agent text of a `TODO` finding, after its location.
pub const TODO_MSG: &str = "No TODO left in code.";

/// An advice rule finding every line holding `NOTE`.
pub const NOTE_RULE: &str = r#"
description: Notes are better kept in the tracker.
severity: advice
enforce:
  - grep: "NOTE"
tests:
  match: [{files: {app.py: "x = 1  # NOTE\n"}}]
"#;
/// The agent text of a `NOTE` finding.
pub const NOTE_MSG: &str = "Notes are better kept in the tracker.";

/// A policy denying `shipit`.
pub const SHIPIT_DENY: &str = r#"
description: Shipping is done by the release pipeline, not by hand.
deny: shipit
tests:
  match: ["shipit now"]
  no_match: ["ls"]
"#;
/// [`SHIPIT_DENY`]'s reason.
pub const SHIPIT_REASON: &str = "Shipping is done by the release pipeline, not by hand.";

/// A grep rule in `no-increase` mode: no more `HACK` lines than the base had (04.38).
pub const NO_MORE_HACKS: &str = r#"
description: No more HACK markers than before.
enforce:
  - grep: "HACK"
    mode: no-increase
tests:
  match:
    - {head: {a.txt: "HACK\n"}, files: {a.txt: "HACK\nHACK\n"}}
"#;

/// A policy keeping `secrets/` out of the session.
pub const READ_SECRETS: &str = r#"
description: The secrets folder stays out of the session.
deny: {read: secrets/**}
tests:
  match: ["Read(secrets/key.txt)"]
  no_match: ["Read(src/app.txt)"]
"#;

/// An on-demand capability: checking a web page in a browser; its text is two lines.
pub const WEB_CHECK: &str = r#"
description: Checks a web page in a browser.
relevant: ["The task needs a page checked in a real browser."]
deliver: on-demand
text: |
  Open the page in the browser and check what it shows.
  Then close it.
"#;

/// A policy that denies `rm` wherever it runs, saying `rm is not used here`.
pub fn no_rm_policy() -> Value {
    json!({
        "description": "rm is not used here.",
        "deny": "rm",
        "tests": {"match": ["rm -rf build"], "no_match": ["ls"]}
    })
}

/// A rule type-checking `**/*.py` with ty's `typecheck` operation.
pub fn ty_rule() -> Value {
    json!({
        "description": "The code type-checks.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": "ty/typecheck", "phase": "typecheck"}],
        "tests": {
            "match": [{"files": {"app.py": "x: int = \"a\"\n"}}],
            "no_match": [{"files": {"app.py": "x: int = 1\n"}}]
        }
    })
}

/// A `pyproject.toml` of a project that declares nothing.
pub const PYPROJECT: &str = "[project]\nname = \"app\"\nversion = \"0\"\n";

/// The files of a project uv manages, which declares nothing, with the lock uv writes for it: applying creates its
/// environment.
pub const UV_PROJECT: [(&str, &str); 2] = [
    ("pyproject.toml", "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n"),
    (
        "uv.lock",
        "version = 1\nrevision = 3\nrequires-python = \">=3.12\"\n\n\
         [[package]]\nname = \"app\"\nversion = \"0\"\nsource = { virtual = \".\" }\n",
    ),
];

/// A `pyproject.toml` of a project `name` that declares nothing: one project beside others.
pub fn pyproject(name: &str) -> String {
    PYPROJECT.replace("app", name)
}

/// A Python project whose active rule runs ty's `typecheck` ([`ty_rule`], pack `t`), with `files` ([`PYPROJECT`]
/// unless they hold a `pyproject.toml`). Not committed.
pub fn ty_project(files: &[(&str, &str)]) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("types", ty_rule())).file("pyproject.toml", PYPROJECT);
    for (path, text) in files {
        p.file(path, text);
    }
    p
}

/// A rule that asks the type service a code question: no `upper()` on what Python types as a string.
pub fn str_upper_rule() -> Value {
    json!({
        "description": "No upper() on strings.",
        "scope": {"language": "python"},
        "enforce": [{"ast-grep": {"rule": {"pattern": "$S.upper()"}, "where": {"S": {"type": {"name": "str"}}}}}],
        "tests": {
            "match": [{"files": {"app.py": "x = 'a'.upper()\n"}}],
            "no_match": [{"files": {"app.py": "x = 1\n"}}]
        }
    })
}

/// A rule running ruff's lint, on the whole project and on the changed files: ruff's server answers it.
pub fn ruff_lint_rule() -> Value {
    json!({
        "description": "The files pass ruff.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [{"run": "ruff/lint", "args": ["."], "phase": "lint", "on_files": {"run": "ruff/lint"}}],
        "tests": {"match": [{"files": {"x.py": "import os\n"}}]}
    })
}

/// A rule enforcing ruff's `codes` on Python files through the tool enforcement, with `fields` set on its `tool`.
pub fn ruff_rule(codes: &[&str], fields: Value) -> Value {
    json!({
        "description": "ruff's checks hold.",
        "scope": {"files": ["**/*.py"]},
        "enforce": [crate::merge(json!({"tool": "ruff", "codes": codes}), fields)],
        "tests": {"match": [{"files": {"app.py": "eval('1')\n"}}]}
    })
}

/// A pack `t` whose `n` rules `r1`... each run a tool found nowhere (06.19), so none can be checked.
pub fn unchecked(n: usize) -> Pack {
    (1..=n).fold(Pack::new("t"), |pack, i| {
        let tool = format!("g{i}");
        pack.tool(&tool, unavailable()).rule(&format!("r{i}"), run_rule(&tool, "lint"))
    })
}

/// A Python project `shop` (`shop.py`, Python 3.12 or later; ruff and ty run there: it declares ty, and uv's lock
/// gives the environment apply creates) with `files` written over it, committed, applied, and what apply wrote
/// committed.
pub fn python_shop(files: &[(&str, &str)]) -> Project {
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = []\n\n\
         [dependency-groups]\ndev = [\"ty\"]\n",
    );
    p.file("shop.py", "def total(xs: list[int]) -> int:\n    return sum(xs)\n");
    for (path, text) in files {
        p.file(path, text);
    }
    p.uv(["lock", "--quiet"]).run().success();
    p.commit_applied();
    p
}

/// The `acme` pack: the TODO rule.
pub fn todo_pack() -> Pack {
    Pack::new("acme").rule("no-todo", TODO_RULE)
}

/// A committed project holding `packs`, applied (`forge apply --yes`), with everything apply wrote committed, so the
/// working tree is clean.
pub fn ready(packs: &[Pack]) -> Project {
    let p = Project::new();
    p.file("README.txt", "A test project.\n");
    for pack in packs {
        p.pack(pack);
    }
    p.commit_applied();
    p
}

// ----- the files Forge writes -----

/// The norms files apply wrote in `.claude/rules/` whose name starts with `forge-<prefix>`, by name, with their text.
pub fn norms_files(p: &Project, prefix: &str) -> Vec<(String, String)> {
    files_below(&p.path(".claude/rules"))
        .into_iter()
        .filter_map(|path| Some((path.file_name()?.to_str()?.to_owned(), fs::read_to_string(&path).ok()?)))
        .filter(|(name, _)| name.starts_with(&format!("forge-{prefix}")) && name.ends_with(".md"))
        .collect()
}

/// A JSON file below the project root.
#[track_caller]
pub fn json_at(p: &Project, rel: &str) -> Value {
    read_json(&p.path(rel))
}

/// A JSON file anywhere.
#[track_caller]
pub fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}\n{text}", path.display()))
}

/// The user level's `settings.json`.
#[track_caller]
pub fn user_settings(p: &Project) -> Value {
    read_json(&p.user_claude_dir().join("settings.json"))
}

/// The strings of the array at the dotted `path` of `value` (empty when absent).
pub fn strings_at(value: &Value, path: &str) -> Vec<String> {
    let items = value.pointer(&format!("/{}", path.replace('.', "/"))).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(|i| i.as_str().map(str::to_string)).collect()
}

/// One hook command as Forge writes it: its event, matcher, hook event, user flag, timeout and options.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The Claude Code event.
    pub event: String,
    /// The group's matcher.
    pub matcher: Option<String>,
    /// The hook event Forge is run with.
    pub hook_event: String,
    /// Whether it is the user level's (`hook --user`).
    pub user: bool,
    /// Its timeout.
    pub timeout: Option<u64>,
    /// `onFailure`.
    pub on_failure: Option<String>,
    /// `asyncRewake`.
    pub async_rewake: bool,
    /// `statusMessage`: the spinner text.
    pub status_message: Option<String>,
    /// The command.
    pub command: String,
}

/// Every hook command of `settings` that runs Forge (`claude-forge hook …`).
pub fn forge_entries(settings: &Value) -> Vec<Entry> {
    let mut out = Vec::new();
    let Some(events) = settings["hooks"].as_object() else {
        return out;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group["hooks"].as_array().into_iter().flatten() {
                let command = hook["command"].as_str().unwrap_or_default().to_string();
                let Some((user, hook_event)) = hook_event_of(&command) else {
                    continue;
                };
                out.push(Entry {
                    event: event.clone(),
                    matcher: group["matcher"].as_str().map(str::to_string),
                    hook_event,
                    user,
                    timeout: hook["timeout"].as_u64(),
                    on_failure: hook["onFailure"].as_str().map(str::to_string),
                    async_rewake: hook["asyncRewake"].as_bool().unwrap_or(false),
                    status_message: hook["statusMessage"].as_str().map(str::to_string),
                    command,
                });
            }
        }
    }
    out
}

/// `(user level, hook event)` of a wrapper command, which ends `exec claude-forge hook [--user] <event>'`; `None` for
/// a command that is not Forge's.
#[track_caller]
fn hook_event_of(command: &str) -> Option<(bool, String)> {
    let (_, hook) = command.rsplit_once("exec claude-forge hook ")?;
    match hook.trim_end_matches('\'').split_whitespace().collect::<Vec<_>>()[..] {
        [event] => Some((false, event.to_string())),
        ["--user", event] => Some((true, event.to_string())),
        _ => panic!("not a hook of one event: {command}"),
    }
}

/// The script inside a wrapper command `sh -c '<script>'`.
#[track_caller]
pub fn wrapper_script(command: &str) -> String {
    let inner = command
        .strip_prefix("sh -c '")
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or_else(|| panic!("not a wrapper command: {command}"));
    inner.to_string()
}

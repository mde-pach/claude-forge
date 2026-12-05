//! Helpers chapters 06, 07 and 08 share: small test tools built on real programs, the rules that call them, and
//! readers of what Forge leaves on disk. Everything here is local to the behaviour suite; the harness lacks it.
//!
//! The test tool `gg` is git, found on the search path (`path_names: [git]`): `git grep` is a real, fast linter that
//! prints `path:line:text`, and `git -c alias.out=!<script> out` runs a tiny shell script through a real tool, which
//! lets a test make the tool print, exit or misbehave exactly as a behaviour needs.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use forge_tests::paths;
use forge_tests::{Project, Run, Value, json};

/// The rule id the gg rules get in pack `t`.
pub(crate) const RULE: &str = "t/no-todo";

/// The git on the search path Forge runs with.
pub(crate) fn git_exe() -> PathBuf {
    std::env::split_paths(&paths::base_path())
        .map(|dir| dir.join("git"))
        .find(|p| p.is_file())
        .expect("git is on the test PATH")
}

/// git's own binary (in its exec path, links resolved), which runs under any name: unlike a launcher shim such as
/// macOS's `/usr/bin/git`, it can be copied or linked as another program.
pub(crate) fn real_git() -> PathBuf {
    let out = Command::new(git_exe())
        .arg("--exec-path")
        .output()
        .expect("git --exec-path runs");
    let exec = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    exec.join("git")
        .canonicalize()
        .unwrap_or_else(|_| git_exe().canonicalize().unwrap_or_else(|_| git_exe()))
}

/// The version Forge reads from that git: the first `x.y[.z]` of `git --version`, as `x.y.z`.
pub(crate) fn git_version() -> String {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let out = Command::new(git_exe())
            .arg("--version")
            .output()
            .expect("git --version runs");
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let re = regex::Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?").expect("test setup");
        let c = re.captures(&text).expect("git prints a version");
        format!(
            "{}.{}.{}",
            &c[1],
            &c[2],
            c.get(3).map_or("0", |m| m.as_str())
        )
    })
    .clone()
}

/// The tool file of `gg`: git, from the search path, whose `lint` is `git grep -n -e TODO` over the files it gets.
/// One range covers every git from 1.0.0; `verified` is far ahead so no "newer than verified" line appears.
pub(crate) fn gg() -> Value {
    json!({
        "description": "git grep, driven as a linter of TODO lines",
        "source": [{"path": {"path_names": ["git"]}}],
        "versions": {
            "verified": "99.0.0",
            "ranges": [{
                "from": "1.0.0",
                "source": "git grep --help",
                "ops": {"lint": ["grep", "--no-index", "-n", "-e", "TODO", "--", "{files}"]}
            }]
        },
        "operations": {"lint": {"files": "many"}},
        "usage": {"exit": [129], "pattern": "^error: unknown (option|switch)"},
        "read": {
            "lint": {
                "files": "scope",
                "exit": {"ok": [1], "found": [0]},
                "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$"}]
            }
        }
    })
}

/// `gg` with one more operation `out`, which runs `script` through git's shell alias (`git -c alias.out=!<script>
/// out`). `script` must hold no `{` or `}` (an operation template reads them as placeholders): write them as the
/// octal escapes `\173` and `\175` in a `printf` format.
pub(crate) fn gg_out(script: &str, reader: Option<Value>) -> Value {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["out"] =
        json!(["-c", format!("alias.out=!{script}"), "out"]);
    tool["operations"]["out"] = json!({});
    if let Some(reader) = reader {
        tool["read"]["out"] = reader;
    }
    tool
}

/// A reader of `out` taking `path:line:message` lines (exit 0 is a run that read its output).
pub(crate) fn out_reader() -> Value {
    json!({
        "files": "none",
        "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$"}]
    })
}

/// A reader of `out` that takes each whole line as a finding about no file.
pub(crate) fn message_reader() -> Value {
    json!({"files": "none", "lines": [{"pattern": "^(?P<message>.+)$"}]})
}

/// A rule whose one enforcement is a `lint` run of `tool`'s `op` over the text files.
pub(crate) fn run_rule(tool: &str, op: &str) -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": tool, "op": op}}}]
    })
}

/// A rule with one `grep` enforcement of `pattern`.
pub(crate) fn grep_rule(pattern: &str) -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": pattern}}]
    })
}

/// A rule running a shell action in `phase`, over the text files.
pub(crate) fn shell_rule(phase: &str, shell: &str) -> Value {
    json!({
        "description": "The shell check passes.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": phase, "whole": {"shell": shell}}}]
    })
}

/// The test pack `t` with `gg` and the rule `t/no-todo` running `gg lint`.
pub(crate) fn gg_project() -> Project {
    let p = Project::new();
    p.pack(
        &forge_tests::Pack::new("t")
            .tool("gg", gg())
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p
}

/// `forge check --all --json`.
pub(crate) fn check_all(p: &Project) -> Run {
    p.forge(["check", "--all", "--json"])
}

/// `forge check --changed --json` (the commit check).
pub(crate) fn check_changed(p: &Project) -> Run {
    p.forge(["check", "--changed", "--json"])
}

/// The texts of a report's notes of `kind`.
#[track_caller]
pub(crate) fn note_texts(run: &Run, kind: &str) -> Vec<String> {
    run.notes()
        .iter()
        .filter(|n| n["kind"] == kind)
        .map(|n| n["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Asserts exactly one note of `kind` whose text is `text`, about `rule`.
#[track_caller]
pub(crate) fn assert_one_note(run: &Run, kind: &str, rule: &str, text: &str) {
    let notes: Vec<Value> = run
        .notes()
        .into_iter()
        .filter(|n| n["text"] == text)
        .collect();
    assert_eq!(notes.len(), 1, "one note {text:?}\n{run:?}");
    assert_eq!(notes[0]["kind"], kind, "{run:?}");
    assert_eq!(notes[0]["rule"], rule, "{run:?}");
}

/// Asserts a note of `kind` whose text starts with `prefix`.
#[track_caller]
pub(crate) fn assert_note_starts(run: &Run, kind: &str, prefix: &str) {
    assert!(
        note_texts(run, kind).iter().any(|t| t.starts_with(prefix)),
        "no {kind} note starting {prefix:?}\n{run:?}"
    );
}

/// The findings of `rule` as `(path, line, message)`, in report order (`path` and `line` empty/0 when absent).
#[track_caller]
pub(crate) fn finding_tuples(run: &Run, rule: &str) -> Vec<(String, u64, String)> {
    run.findings_of(rule)
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap_or_default().to_string(),
                f["line"].as_u64().unwrap_or(0),
                f["message"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// stdout and stderr together, for a message whose stream the spec leaves open.
pub(crate) fn out(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}

/// `forge pack validate --json`'s issues of severity other than warning, which must make it exit 1.
#[track_caller]
pub(crate) fn load_errors(p: &Project) -> Vec<Value> {
    let run = p.forge(["pack", "validate", "--json"]);
    run.exit(1);
    run.json_lines()
        .into_iter()
        .filter(|i| i["severity"] != "warning")
        .collect()
}

/// Asserts a load issue in a file ending with `file`, whose message contains `message`.
#[track_caller]
pub(crate) fn assert_refused(p: &Project, file: &str, message: &str) {
    let issues = load_errors(p);
    assert!(
        issues
            .iter()
            .any(|i| i["file"].as_str().is_some_and(|f| f.ends_with(file))
                && i["message"].as_str().is_some_and(|m| m.contains(message))),
        "no load issue in {file} saying {message:?}: {issues:#?}"
    );
}

/// Asserts the packs load: `forge pack validate --json` exits 0.
#[track_caller]
pub(crate) fn assert_loads(p: &Project) {
    p.forge(["pack", "validate", "--json"]).success();
}

/// The text of a bundled pack file (`packs/<rel>`), read from the workspace.
pub(crate) fn bundled(rel: &str) -> String {
    let path = paths::workspace_root().join("packs").join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A bundled tool file without its `provision` and `serve` sections: what a project pack may hold to replace it.
pub(crate) fn bundled_without_provision(rel: &str) -> String {
    let text = bundled(rel);
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        let top = !line.starts_with(' ') && !line.starts_with('#') && !line.is_empty();
        if top {
            skipping = line.starts_with("provision:") || line.starts_with("serve:");
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The pin (`provision.version`) of a bundled tool file.
pub(crate) fn bundled_pin(rel: &str) -> String {
    let text = bundled(rel);
    let re = regex::Regex::new(r#"(?m)^provision:\n(?:\s*#.*\n)*\s+version:\s*"?([^"\s]+)"?"#)
        .expect("test setup");
    re.captures(&text)
        .unwrap_or_else(|| panic!("packs/{rel} has no provision.version"))[1]
        .to_string()
}

/// actionlint's tool file, a small release binary Forge pins.
pub(crate) const ACTIONLINT: &str = "github-actions/tools/actionlint.yaml";
/// ruff's tool file (a PyPI package, installed by uv).
pub(crate) const RUFF: &str = "python/tools/ruff.yaml";

/// A rule of pack `t` that lints the workflows with actionlint.
pub(crate) fn actionlint_rule() -> Value {
    json!({
        "description": "Workflows are valid.",
        "scope": {"files": [".github/workflows/*.yml"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": "actionlint", "op": "lint"}}}]
    })
}

/// A workflow actionlint reports at line 6 (`github.events` is no property of `github`).
pub(crate) const BAD_WORKFLOW: &str = "on: push\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo \"${{ github.events }}\"\n";

/// A project whose pack `t` lints its one bad workflow with actionlint (rule `t/workflows`).
pub(crate) fn actionlint_project() -> Project {
    let p = Project::new();
    p.pack(&forge_tests::Pack::new("t").rule("workflows", actionlint_rule()));
    p.file(".github/workflows/ci.yml", BAD_WORKFLOW);
    p
}

/// The executable named `name` anywhere below `dir`.
pub(crate) fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == name) && path.is_file() {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_named(&path, name)
        {
            return Some(found);
        }
    }
    None
}

/// The installed pin `<tool>/<version>` in the shared cache (or the read-only one), installing it first through a
/// throwaway project's `forge check` when absent. Returns its executable named `exe`.
pub(crate) fn installed_pin(
    tool: &str,
    version: &str,
    exe: &str,
    install: impl Fn() -> Project,
) -> PathBuf {
    let roots: Vec<PathBuf> = paths::readonly_tool_cache()
        .into_iter()
        .chain([paths::shared_cache_root()])
        .collect();
    let lookup = || {
        roots
            .iter()
            .find_map(|root| find_named(&root.join("tools").join(tool).join(version), exe))
    };
    if let Some(found) = lookup() {
        return found;
    }
    let p = install();
    check_all(&p);
    lookup().unwrap_or_else(|| panic!("{tool} {version} was not installed in the shared cache"))
}

/// The real actionlint pin's executable, from the shared cache.
pub(crate) fn actionlint_exe() -> PathBuf {
    installed_pin(
        "actionlint",
        &bundled_pin(ACTIONLINT),
        "actionlint",
        actionlint_project,
    )
}

/// Links `target` as `<sandbox>/<dir>/<name>` and puts that directory first on the project's `PATH`.
pub(crate) fn on_path(p: &Project, dir: &str, name: &str, target: &Path) -> PathBuf {
    let bin = p.sandbox().join(dir);
    fs::create_dir_all(&bin).expect("test setup");
    let link = bin.join(name);
    std::os::unix::fs::symlink(target, &link).expect("test setup");
    p.env(
        "PATH",
        &format!(
            "{}:{}:{}",
            bin.display(),
            p.sandbox_bin().display(),
            paths::base_path()
        ),
    );
    link
}

/// Copies `from` to `rel` below the project root and makes it executable (a real program at a repository path).
pub(crate) fn copy_exe(p: &Project, from: &Path, rel: &str) {
    use std::os::unix::fs::PermissionsExt;
    let to = p.path(rel);
    fs::create_dir_all(to.parent().expect("test setup")).expect("test setup");
    fs::copy(from, &to).expect("test setup");
    fs::set_permissions(&to, fs::Permissions::from_mode(0o755)).expect("test setup");
}

/// The hex sha256 of `text`, by the system's `sha256sum` or `shasum -a 256`.
pub(crate) fn sha256_hex(text: &str) -> String {
    use std::io::Write;
    let tries: [(&str, &[&str]); 2] = [("sha256sum", &[]), ("shasum", &["-a", "256"])];
    for (prog, args) in tries {
        let Ok(mut child) = Command::new(prog)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
        else {
            continue;
        };
        child
            .stdin
            .take()
            .expect("test setup")
            .write_all(text.as_bytes())
            .expect("test setup");
        let out = child.wait_with_output().expect("test setup");
        if out.status.success() {
            return String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
        }
    }
    panic!("neither sha256sum nor shasum runs here")
}

/// The project's repo id (spec 12.45): the first 16 hex digits of the sha256 of its physical root.
pub(crate) fn repo_id(p: &Project) -> String {
    sha256_hex(&p.root().display().to_string())[..16].to_string()
}

/// The project's directory under the state root.
pub(crate) fn repo_state(p: &Project) -> PathBuf {
    p.state_root().join(repo_id(p))
}

/// Every file below `dir`, recursively (empty when it does not exist).
pub(crate) fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(files_below(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// Whether some file below `dir` contains `text`.
pub(crate) fn some_file_has(dir: &Path, text: &str) -> bool {
    files_below(dir)
        .iter()
        .any(|f| fs::read(f).is_ok_and(|b| String::from_utf8_lossy(&b).contains(text)))
}

/// Asserts `value[key]`, rendered as JSON, contains `text`.
#[track_caller]
pub(crate) fn section_has(value: &Value, key: &str, text: &str) {
    let section = value[key].to_string();
    assert!(section.contains(text), "{key} lacks {text:?}: {section}");
}

/// Asserts `value[key]`, rendered as JSON, does not contain `text`.
#[track_caller]
pub(crate) fn section_lacks(value: &Value, key: &str, text: &str) {
    let section = value[key].to_string();
    assert!(!section.contains(text), "{key} has {text:?}: {section}");
}

/// Runs `forge <args>` with an empty cache of the test's own and no read-only tool cache: nothing is installed.
pub(crate) fn cold<I, S>(p: &Project, args: I) -> forge_tests::Forge<'_>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString>,
{
    p.private_cache();
    p.forge_cmd().args(args).env_remove("FORGE_TOOL_CACHE")
}

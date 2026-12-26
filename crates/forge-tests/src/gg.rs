//! `gg`, the test tool, and the rules that call it. Real programs only: `gg` is git, found on the search path
//! (`programs: [git]`). `git grep` is a real, fast linter that prints `path:line:text`, and `git -c
//! alias.out=!<script> out` runs a tiny shell script through a real tool, which lets a test make the tool print, exit
//! or misbehave exactly as a behaviour needs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::files::copy_exe;
use crate::fixtures::grep_rule_at;
use crate::pack::Pack;
use crate::paths;
use crate::process::must_run;
use crate::project::Project;

/// The git on the search path Forge runs with.
pub fn git_exe() -> PathBuf {
    let path = paths::base_path();
    paths::find_in(&path, "git").unwrap_or_else(|| panic!("git is not on the test PATH ({path})"))
}

/// git's own binary (in its exec path, links resolved), which runs under any name: unlike a launcher shim such as
/// macOS's `/usr/bin/git`, it can be copied or linked as another program.
pub fn real_git() -> PathBuf {
    let exec = must_run(Command::new(git_exe()).arg("--exec-path"));
    let git = Path::new(exec.trim()).join("git");
    git.canonicalize().unwrap_or_else(|e| panic!("{} is not there: {e}", git.display()))
}

/// The version Forge reads from that git: the first `x.y[.z]` of `git --version`, as `x.y.z`.
pub fn git_version() -> String {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let text = must_run(Command::new(git_exe()).arg("--version"));
        let re = regex::Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?").unwrap_or_else(|e| panic!("{e}"));
        let c = re.captures(&text).unwrap_or_else(|| panic!("git prints no version: {text}"));
        format!("{}.{}.{}", &c[1], &c[2], c.get(3).map_or("0", |m| m.as_str()))
    })
    .clone()
}

/// The arguments of `gg lint`.
pub const LINT_TODO: &[&str] = &["grep", "--no-index", "-n", "-e", "TODO", "--", "{files}"];

/// The tool file of `gg`: git, from the search path, whose `lint` is `git grep -n -e TODO` over the files it gets.
/// It covers every git from 1.0.0; `tested` is far ahead so no "newer than" line appears.
pub fn gg() -> Value {
    json!({
        "description": "git grep, driven as a linter of TODO lines",
        "source": ["path"],
        "programs": ["git"],
        "releases": {"covers": "1.0.0", "tested": "99.0.0", "sources": {"1.0.0": "git grep --help"}},
        "operations": {
            "lint": {
                "args": LINT_TODO,
                "findings": {
                    "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$"],
                    "exits": {"ok": [1], "found": [0]}
                }
            }
        },
        "usage": {"exit": [129], "pattern": "^error: unknown (option|switch)"},
        "errors": {"stream": "stderr"}
    })
}

/// `gg` covering the releases from `covers`, the words of its `lint` by release.
pub fn released(covers: &str, args: Value) -> Value {
    let mut tool = gg();
    let changes = args.as_object().into_iter().flat_map(|m| m.keys()).map(String::as_str);
    let sources: serde_json::Map<String, Value> =
        std::iter::once(covers).chain(changes).map(|v| (v.to_owned(), json!("git's release notes"))).collect();
    tool["releases"] = json!({"covers": covers, "tested": "99.0.0", "sources": sources});
    tool["operations"]["lint"]["args"] = args;
    tool
}

/// [`gg_op`] with the operation `out`.
pub fn gg_out(script: &str, findings: Option<Value>) -> Value {
    gg_op("out", script, findings)
}

/// `gg` with one more operation `op`, which runs `script` through git's shell alias (`git -c alias.<op>=!<script>
/// <op>`). `script` must hold no `{` or `}` (an operation's words read them as placeholders): write them as the
/// octal escapes `\173` and `\175` in a `printf` format.
pub fn gg_op(op: &str, script: &str, findings: Option<Value>) -> Value {
    let mut tool = gg();
    tool["operations"][op] = json!({"args": ["-c", format!("alias.{op}=!{script}"), op]});
    if let Some(findings) = findings {
        tool["operations"][op]["findings"] = findings;
    }
    tool
}

/// Findings of `out` in `path:line:level:message` lines: an `error` blocks, a `warning` is advice (06.79).
pub fn findings_by_level() -> Value {
    json!({
        "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<level>[a-z]+):(?P<message>.*)$"],
        "levels": {"error": "blocks", "warning": "advises"},
        "exits": {"ok": [0]}
    })
}

/// [`gg`] found nowhere: its one source is the project's, which holds no copy (06.19).
pub fn unavailable() -> Value {
    let mut tool = gg();
    from(&mut tool, &["project"]);
    tool
}

/// Has `tool` found under its own id in `source`.
pub fn from(tool: &mut Value, source: &[&str]) {
    tool["source"] = json!(source);
    tool.as_object_mut().expect("a tool is a map").remove("programs");
}

/// Findings of `out` in `path:line:message` lines (exit 0 is a run that worked).
pub fn out_findings() -> Value {
    json!({
        "lines": ["^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$"],
        "exits": {"ok": [0]}
    })
}

/// Findings of `out`: each whole line, about no file.
pub fn message_findings() -> Value {
    json!({"lines": ["^(?P<message>.+)$"], "exits": {"ok": [0]}})
}

/// A rule whose one enforcement is a `lint` run of `tool`'s `op` over the text files. Its match case (a `TODO` line
/// in `app.txt`) holds for `gg lint` and for an op that reports a finding whatever the files, such as an `out`
/// script printing `app.txt:1:...`.
pub fn run_rule(tool: &str, op: &str) -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": format!("{tool}/{op}"), "phase": "lint"}],
        "tests": {"match": [file_case("app.txt", "TODO\n")]}
    })
}

/// A rule with one `grep` enforcement of `pattern` over the text files.
pub fn grep_rule(pattern: &str) -> Value {
    grep_rule_at("No TODO is left in the text files.", pattern, &["**/*.txt"], "a.txt", &format!("{pattern}\n"))
}

/// A rule that counts `TODO` in the text files: a change may not add one.
pub fn no_more_todo() -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": "TODO", "mode": "no-increase"}}],
        "tests": {
            "match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nTODO\n"}}],
            "no_match": [{"head": {"a.txt": "TODO\n"}, "files": {"a.txt": "TODO\nfine\n"}}]
        }
    })
}

/// A rule running a shell action in `phase`, over the text files. Its match case holds for a script that exits 1
/// (its output is a finding, 04.130) and for [`CLEAN_SHELL`].
pub fn shell_rule(phase: &str, shell: &str) -> Value {
    json!({
        "description": "The shell check passes.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"shell": shell, "phase": phase}],
        "tests": {"match": [file_case("a.txt", "BROKEN\n")]}
    })
}

/// A shell check that passes on a project whose text files hold no `BROKEN` line, and reports one that does: a
/// script that passes on the test projects and still has a true match case.
pub const CLEAN_SHELL: &str = "! grep -rqs BROKEN --include='*.txt' .";

/// `script`, first reporting (exit 1) a project whose text files hold a `BROKEN` line: a script that never finds
/// anything on its own then has a true match case in [`shell_rule`]'s tests.
pub fn or_broken(script: &str) -> String {
    format!("grep -rqs BROKEN --include='*.txt' . && exit 1; {script}")
}

/// A case of a rule's tests (04.83) whose change is one file of `text` written at `path`.
pub fn file_case(path: &str, text: &str) -> Value {
    json!({"files": {path: text}})
}

/// A project whose test pack `t` holds `gg` and the rule `t/no-todo` running `gg lint`.
pub fn gg_project() -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").tool("gg", gg()).rule("no-todo", run_rule("gg", "lint")));
    p
}

/// A project of the test ecosystem `acmeeco` (manager `acmepm`, by its `acme.lock`), whose ecosystem finds its
/// environment with `find`, and whose manager's `environment` is `environment` (`null`: it has none); the rule
/// `t/no-todo` runs gg from the project's environment on `app.txt`'s TODO.
pub fn acmeeco_project(find: Value, environment: Value) -> Project {
    let mut manager = json!({"ecosystem": "acmeeco", "says": "This project uses acmepm."});
    if !environment.is_null() {
        manager["environment"] = environment;
    }
    let p = Project::new();
    p.pack(
        &Pack::new("t")
            .ecosystem(json!({
                "ecosystems": {"acmeeco": {"manager": "acme.pm", "environment": {"find": find, "bin": "bin"}}},
                "facts": {"acme.pm": "none"},
                "signals": {"acme.pm": [{"rank": 10, "value": "acmepm", "when": {"files": ["acme.lock"]}}]},
                "managers": {"acmepm": manager},
            }))
            .tool("gg", unavailable())
            .rule("no-todo", run_rule("gg", "lint")),
    );
    p.file("acme.lock", "").file("app.txt", "TODO\n");
    p
}

/// An environment at `dir` whose `bin` holds gg.
pub fn env_with_gg(dir: &Path) {
    copy_exe(&real_git(), &dir.join("bin/gg"));
}

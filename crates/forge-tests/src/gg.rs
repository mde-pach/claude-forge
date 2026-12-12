//! `gg`, the test tool, and the rules that call it. Real programs only: `gg` is git, found on the search path
//! (`path_names: [git]`). `git grep` is a real, fast linter that prints `path:line:text`, and `git -c
//! alias.out=!<script> out` runs a tiny shell script through a real tool, which lets a test make the tool print, exit
//! or misbehave exactly as a behaviour needs.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::pack::Pack;
use crate::paths;
use crate::project::Project;

/// The git on the search path Forge runs with.
pub fn git_exe() -> PathBuf {
    std::env::split_paths(&paths::base_path())
        .map(|dir| dir.join("git"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("git is not on the test PATH ({})", paths::base_path()))
}

/// git's own binary (in its exec path, links resolved), which runs under any name: unlike a launcher shim such as
/// macOS's `/usr/bin/git`, it can be copied or linked as another program.
pub fn real_git() -> PathBuf {
    let exec = Command::new(git_exe())
        .arg("--exec-path")
        .output()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        .unwrap_or_else(|e| panic!("git --exec-path does not run: {e}"));
    exec.join("git").canonicalize().unwrap_or_else(|_| git_exe().canonicalize().unwrap_or_else(|_| git_exe()))
}

/// The version Forge reads from that git: the first `x.y[.z]` of `git --version`, as `x.y.z`.
pub fn git_version() -> String {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(|| {
        let out = Command::new(git_exe())
            .arg("--version")
            .output()
            .unwrap_or_else(|e| panic!("git --version does not run: {e}"));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let re = regex::Regex::new(r"(\d+)\.(\d+)(?:\.(\d+))?").unwrap_or_else(|e| panic!("{e}"));
        let c = re.captures(&text).unwrap_or_else(|| panic!("git prints no version: {text}"));
        format!("{}.{}.{}", &c[1], &c[2], c.get(3).map_or("0", |m| m.as_str()))
    })
    .clone()
}

/// The tool file of `gg`: git, from the search path, whose `lint` is `git grep -n -e TODO` over the files it gets.
/// One range covers every git from 1.0.0; `verified` is far ahead so no "newer than verified" line appears.
pub fn gg() -> Value {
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
        "errors": {"stream": "stderr"},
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
pub fn gg_out(script: &str, reader: Option<Value>) -> Value {
    let mut tool = gg();
    tool["versions"]["ranges"][0]["ops"]["out"] = json!(["-c", format!("alias.out=!{script}"), "out"]);
    tool["operations"]["out"] = json!({});
    if let Some(reader) = reader {
        tool["read"]["out"] = reader;
    }
    tool
}

/// A reader of `out` taking `path:line:level:message` lines, `error` an error and `warning` advice (06.79).
pub fn severity_reader() -> Value {
    json!({
        "files": "none",
        "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<level>[a-z]+):(?P<message>.*)$"}],
        "severity": {"field": "level", "error": ["error"], "advice": ["warning"]}
    })
}

/// [`gg`] found nowhere: its one source is the project's, which holds no copy (06.19).
pub fn unavailable() -> Value {
    let mut tool = gg();
    tool["source"] = json!(["project"]);
    tool
}

/// A reader of `out` taking `path:line:message` lines (exit 0 is a run that read its output).
pub fn out_reader() -> Value {
    json!({
        "files": "none",
        "lines": [{"pattern": "^(?P<path>[^:]+):(?P<line>[0-9]+):(?P<message>.*)$"}]
    })
}

/// A reader of `out` that takes each whole line as a finding about no file.
pub fn message_reader() -> Value {
    json!({"files": "none", "lines": [{"pattern": "^(?P<message>.+)$"}]})
}

/// A rule whose one enforcement is a `lint` run of `tool`'s `op` over the text files. Its match case (a `TODO` line
/// in `app.txt`) holds for `gg lint` and for an op that reports a finding whatever the files, such as an `out`
/// script printing `app.txt:1:...`.
pub fn run_rule(tool: &str, op: &str) -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": "lint", "whole": {"tool": tool, "op": op}}}],
        "tests": {"match": [file_case("app.txt", "TODO\n")]}
    })
}

/// A rule with one `grep` enforcement of `pattern` over the text files.
pub fn grep_rule(pattern: &str) -> Value {
    json!({
        "description": "No TODO is left in the text files.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"grep": {"pattern": pattern}}],
        "tests": {
            "match": [file_case("a.txt", &format!("{pattern}\n"))],
            "no_match": [file_case("a.txt", "fine\n")]
        }
    })
}

/// A rule running a shell action in `phase`, over the text files. Its match case holds for a script that exits 1
/// (its output is a finding, 04.130) and for [`CLEAN_SHELL`].
pub fn shell_rule(phase: &str, shell: &str) -> Value {
    json!({
        "description": "The shell check passes.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": phase, "whole": {"shell": shell}}}],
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

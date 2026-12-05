//! Spec chapter 08: runs (spec/08-runs.md).
//!
//! One test per behaviour, named `s08_<M>_<slug>` after behaviour 08.M; a behaviour with several observable cases
//! (08.6 is one per cell of the run policy table) has one test per case, `s08_<M>_<letter>_<slug>`. Rules are grep
//! patterns and shell actions of the test pack `t`, and `gg` (git, see `s06_tools::support`) where a tool is needed.
//!
//! Not observable from outside (no test):
//! - 08.12, 08.13, 08.14 (how added lines are computed and formatted base copies kept: internal to attribution),
//!   08.21 (concurrency inside a phase; its result equals a sequential run's), 08.44 (how the base tree copy is
//!   built), 08.48 (self-attributed findings are taken as they are: no outside difference from 08.41), 08.54 and
//!   08.55 (budget accounting and process groups), 08.56, 08.57, 08.58, 08.59, 08.60, 08.61, 08.64, 08.65 (the
//!   contract between the engine and its functions and pack extensions, which no repository can supply).
//! - 08.26: needs a scratch rule's tool codes and the tool's configuration built from them (ruff's), driven by a
//!   session's scratch directory; left to the session chapter's tests.

use std::fs;

use forge_tests::{Pack, Project, Run, Value, json};

use crate::s06_tools::support::*;

/// The rules that ran in a `--json` run report.
fn ran(run: &Run) -> Vec<String> {
    run.json()["ran"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r.as_str().map(str::to_string))
        .collect()
}

#[track_caller]
fn assert_not_ran(run: &Run, rule: &str) {
    assert!(!ran(run).iter().any(|r| r == rule), "{rule} ran\n{run:?}");
}

/// The description of the grep rules here: the message of each of their findings.
const SAYS: &str = "No TODO is left in the text files.";

/// A project with `t/no-todo` (grep TODO over the text files) and these extra rules of `t`.
fn grep_project(extra: &[(&str, Value)]) -> Project {
    let p = Project::new();
    let mut pack = Pack::new("t").rule("no-todo", grep_rule("TODO"));
    for (name, rule) in extra {
        pack = pack.rule(name, rule.clone());
    }
    p.pack(&pack);
    p
}

/// `grep_rule` with a severity.
fn grep_with_severity(severity: &str) -> Value {
    let mut rule = grep_rule("TODO");
    rule["severity"] = json!(severity);
    rule
}

/// A project with one rule `t/no-todo` given whole.
fn one_rule(rule: Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("t").rule("no-todo", rule));
    p
}

/// A session after `forge apply --yes`, its turn opened by a prompt.
fn turn(p: &Project) -> forge_tests::Session<'_> {
    p.forge(["apply", "--yes"]).success();
    let s = p.session();
    s.session_start("startup");
    s.prompt("tidy the notes");
    s
}

/// A rule whose `run` enforcement in `phase` has a `files` action `files_shell` and a `whole` action
/// [`CLEAN_SHELL`] (passing on the test projects; its match case a `BROKEN` line).
fn files_rule(phase: &str, files_shell: &str) -> Value {
    json!({
        "description": "The files check passes.",
        "scope": {"files": ["**/*.txt"]},
        "enforce": [{"run": {"phase": phase, "whole": {"shell": CLEAN_SHELL}, "files": {"shell": files_shell}}}],
        "tests": {"match": [file_case("a.txt", "BROKEN\n")]}
    })
}

/// A formatter that rewrites every file it is given to `formatted`.
const FORMATTER: &str = r#"for f in {files}; do printf 'formatted\n' > "$f"; done"#;

mod change;
mod steps;

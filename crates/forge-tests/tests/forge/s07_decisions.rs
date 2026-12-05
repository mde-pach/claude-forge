//! Spec chapter 07: decisions (spec/07-decisions.md).
//!
//! One test per behaviour, named `s07_<M>_<slug>` after behaviour 07.M; a behaviour with several observable cases
//! has one test per case, `s07_<M>_<letter>_<slug>`. The test pack `t` holds grep rules (no tool needed) and, where a
//! behaviour needs one, a child pack `t/child`, a policy, a capability or a setup.
//!
//! Not observable from outside (no test):
//! - 07.25, 07.26, 07.27: apply asks only at a terminal, and the fixture runs every command on pipes (a pseudo-terminal
//!   helper would make them testable).

use forge_tests::{Pack, Project, Run};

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
fn assert_ran(run: &Run, rule: &str) {
    assert!(
        ran(run).iter().any(|r| r == rule),
        "{rule} did not run\n{run:?}"
    );
}

#[track_caller]
fn assert_not_ran(run: &Run, rule: &str) {
    assert!(!ran(run).iter().any(|r| r == rule), "{rule} ran\n{run:?}");
}

/// Pack `t` with `t/no-todo` (grep TODO) and child pack `t/child` with `t/child/no-fixme` (grep FIXME).
fn tree() -> Pack {
    Pack::new("t")
        .rule("no-todo", grep_rule("TODO"))
        .child(Pack::new("child").rule("no-fixme", grep_rule("FIXME")))
}

/// A project with [`tree`] and a text file holding a TODO and a FIXME.
fn project() -> Project {
    let p = Project::new();
    p.pack(&tree());
    p.file("app.txt", "TODO one\nFIXME two\n");
    p
}

const CHILD: &str = "t/child/no-fixme";

mod file_and_decisions;
mod personal_accept_settings;

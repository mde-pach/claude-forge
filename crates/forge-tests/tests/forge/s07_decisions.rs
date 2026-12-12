//! Spec chapter 07: decisions (spec/07-decisions.md).
//!
//! One test per behaviour, named `s07_<M>_<slug>` after behaviour 07.M; a behaviour with several observable cases
//! has one test per case, `s07_<M>_<letter>_<slug>`. The test pack `t` holds grep rules (no tool needed) and, where a
//! behaviour needs one, a child pack `t/child`, a policy, a capability or a setup.
//! 07.25–07.27 run `forge apply` under a pseudo-terminal (`Forge::terminal`) and answer its tour (10.79).

use forge_tests::{Pack, Project, Run};

use forge_tests::files::some_file_has;
use forge_tests::fixtures::*;
use forge_tests::gg::*;
use forge_tests::report::*;

/// Pack `t` with `t/no-todo` (grep TODO) and child pack `t/child` with `t/child/no-fixme` (grep FIXME).
fn tree() -> Pack {
    Pack::new("t").rule("no-todo", grep_rule("TODO")).child(Pack::new("child").rule("no-fixme", grep_rule("FIXME")))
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

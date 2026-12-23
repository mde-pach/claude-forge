//! Spec chapter 09: session (hooks) (spec/09-*.md).
//!
//! One test per behaviour, named `s09_<M>_<slug>` after behaviour 09.M. The tests drive the real hook protocol
//! (`claude-forge hook <event>`, one process per call) through `Session`; the submodules follow the chapter's
//! sections.

// Not observable: 09.17 (a hook resolves its scope once per process), 09.35 (what the turn snapshot holds inside
// the store), 09.39 (what the type service is told when a turn opens), 09.106 (the store's items as files), 09.109
// (a panic cannot be caused from outside).
// 09.107 is with the post-tool tests, 09.112 too (a hook's own CPU time).
// 09.40 and 09.99 ask the harness's loopback capability selector (`forge_tests::Selector`), in `triggers`.

pub(crate) mod support;

mod entries;
mod plan;
mod post_tool;
mod pre_tool;
mod review;
mod start;
mod state;
mod stop;
mod triggers;
mod turn;

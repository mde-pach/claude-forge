//! Spec chapter 09: session (hooks) (spec/09-*.md).
//!
//! One test per behaviour, named `s09_<M>_<slug>` after behaviour 09.M. The tests drive the real hook protocol
//! (`claude-forge hook <event>`, one process per call) through `Session`; the submodules follow the chapter's
//! sections.

// Not observable: 09.17 (a hook resolves its scope once per process), 09.35 (what the turn snapshot holds inside
// the store), 09.39 (what the type service is told when a turn opens), 09.106 (the store's items as files), 09.109
// (a panic cannot be caused from outside).
// Need a harness helper (a capability selector endpoint to answer the selector's calls): 09.40, 09.99.

pub(crate) mod support;

mod entries;
mod plan;
mod post_tool;
mod pre_tool;
mod review;
mod start;
mod state;
mod stop;
mod turn;

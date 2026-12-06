//! Behaviour policies (spec 04.118–04.124): counts of the session's calls per agent, a decision when a count is
//! reached, then a quiet period.
//!
//! No storage here: the caller hands over the agent's [`BehaviourState`] of a policy (only for a call the policy
//! counts, resets or decides, 09.47) and records the state the decision returns.

use std::collections::BTreeMap;

use forge_packs::model::guard::{Behaviour, CallMatcher, CallTarget, Files, Quiet};
use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::line::{Line, SimpleCommand};
use crate::matcher::Holds;
use crate::model::CommandModels;
use crate::permission::FileTool;

/// A moment, in milliseconds since the Unix epoch (from the caller's clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Moment(pub u64);

impl Moment {
    /// `seconds` later.
    pub fn after(self, seconds: u64) -> Moment {
        Moment(self.0.saturating_add(seconds.saturating_mul(1000)))
    }
}

/// Until when a behaviour lets calls through after deciding one (04.122).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QuietUntil {
    /// Not quiet.
    #[default]
    No,
    /// Until this moment.
    Moment(Moment),
    /// For the rest of the session.
    Session,
}

/// What a session keeps for one behaviour policy and one agent (09 "behaviour counts").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BehaviourState {
    /// The calls of each kind counted since the counts last restarted.
    pub counts: BTreeMap<String, u32>,
    /// When the last counted call was made.
    pub last: Option<Moment>,
    /// The quiet period.
    pub quiet: QuietUntil,
}

impl BehaviourState {
    fn is_quiet(&self, now: Moment) -> bool {
        match self.quiet {
            QuietUntil::No => false,
            QuietUntil::Moment(m) => now < m,
            QuietUntil::Session => true,
        }
    }
}

/// A tool call, as the policies see it.
#[derive(Debug, Clone)]
pub struct ToolCall<'a> {
    /// The tool's name, as Claude Code gives it.
    pub tool: &'a str,
    /// What it does.
    pub act: Act<'a>,
}

impl ToolCall<'_> {
    /// Claude Code's shell tool.
    pub const SHELL: &'static str = "Bash";
    /// The input key holding the shell tool's command line.
    pub const COMMAND_KEY: &'static str = "command";
    /// The input keys naming a file tool's file (`Read`, `Edit`, `Write`, the notebook tools), then the path a search
    /// tool searches (`Grep`, `Glob`): resolution 158, the one place these keys are written.
    pub const PATH_KEYS: [&'static str; 3] = ["file_path", "notebook_path", "path"];

    /// The command line of a shell call's input.
    pub fn command(input: &serde_json::Value) -> Option<&str> {
        input.get(Self::COMMAND_KEY).and_then(serde_json::Value::as_str)
    }

    /// The paths a file tool's input names, in key order.
    pub fn paths(input: &serde_json::Value) -> Vec<&str> {
        Self::PATH_KEYS.iter().filter_map(|k| input.get(*k).and_then(serde_json::Value::as_str)).collect()
    }
}

/// What a tool call does.
#[derive(Debug, Clone)]
pub enum Act<'a> {
    /// Runs a command line (Bash), parsed.
    Command(&'a Line),
    /// Reads or edits files: a file tool, or a tool server's read or edit (04.97), with the paths as written.
    Files(FileTool, Vec<&'a str>),
    /// Anything else.
    Other,
}

/// Whether the file `written` (as the call names it) matches `files`.
fn names_file(files: &Files, written: &str, ctx: &Context<'_>) -> bool {
    let abs = ctx.absolute(written);
    let rel = forge_core::relpath::relative_to(ctx.root, &abs);
    let shown = rel.as_deref().unwrap_or(written);
    files.globs.is_match(shown)
        || rel.as_deref().is_some_and(|r| files.roles.iter().any(|role| ctx.world.has_role(r, role)))
}

/// Made only of roles holding no file here: it matches nothing (04.123).
fn inert(files: &Files, ctx: &Context<'_>) -> bool {
    files.globs.is_empty() && files.roles.iter().all(|r| ctx.world.role_is_empty(r))
}

/// Whether a word of `cmd` that is not a command name matches `files`.
fn command_names_file(cmd: &SimpleCommand, files: &Files, ctx: &Context<'_>) -> bool {
    cmd.words.iter().enumerate().any(|(i, w)| !cmd.positions.contains(&i) && names_file(files, &w.text, ctx))
}

/// Whether the call matcher `m` holds for `call`.
fn call_holds(m: &CallMatcher, call: &ToolCall<'_>, ctx: &Context<'_>, models: &CommandModels) -> bool {
    if m.files.as_ref().is_some_and(|f| inert(f, ctx)) {
        return false;
    }
    match &m.target {
        CallTarget::Tool(t) => {
            t.matches(call.tool)
                && m.files.as_ref().is_none_or(|f| match &call.act {
                    Act::Files(_, paths) => paths.iter().any(|p| names_file(f, p, ctx)),
                    Act::Command(_) | Act::Other => false,
                })
        }
        CallTarget::Command(c) => {
            let Act::Command(line) = &call.act else {
                return false;
            };
            line.commands.iter().any(|cmd| {
                c.matches(cmd, line, models) && m.files.as_ref().is_none_or(|f| command_names_file(cmd, f, ctx))
            })
        }
    }
}

/// What `call` is to the behaviour `b`, before any state is read.
pub(crate) fn classify(b: &Behaviour, call: &ToolCall<'_>, ctx: &Context<'_>, models: &CommandModels) -> Class {
    let holds = |m: &CallMatcher| call_holds(m, call, ctx, models);
    if b.reset.iter().any(holds) {
        return Class::Reset;
    }
    match b.kinds.iter().position(|k| k.calls.iter().any(holds)) {
        Some(i) => Class::Counted(i, b.decides.as_ref().is_none_or(|ms| ms.iter().any(holds))),
        None => Class::Untouched,
    }
}

/// The call of class `class` against `state` at `now`: whether the behaviour `b` decides it, and the state after it.
pub(crate) fn step(b: &Behaviour, class: Class, state: &BehaviourState, now: Moment) -> (bool, BehaviourState) {
    let mut st = state.clone();
    let decided = match class {
        Class::Untouched => false,
        Class::Reset => {
            st.counts.clear();
            false
        }
        Class::Counted(..) if st.is_quiet(now) => false,
        Class::Counted(i, decides) => {
            if let (Some(gap), Some(last)) = (b.gap, st.last)
                && now > last.after(gap)
            {
                st.counts.clear();
            }
            st.last = Some(now);
            let Some(kind) = b.kinds.get(i) else {
                return (false, st);
            };
            let n = st.counts.entry(kind.name.clone()).or_default();
            *n += 1;
            let n = *n;
            let total: u32 = st.counts.values().sum();
            if kind.limit.is_some_and(|l| n >= l) || b.total.is_some_and(|t| total >= t) {
                st.counts.clear();
                decides
            } else {
                false
            }
        }
    };
    if decided {
        st.quiet = match b.quiet {
            None => st.quiet,
            Some(Quiet::Seconds(s)) => QuietUntil::Moment(now.after(s)),
            Some(Quiet::Session) => QuietUntil::Session,
        };
    }
    (decided, st)
}

/// What a call is to one behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// Not counted, reset or decided: no state is read (09.47).
    Untouched,
    /// Restarts the counts.
    Reset,
    /// Counted as the kind at this index; decided, when true, if it brings a count to its bound.
    Counted(usize, bool),
}

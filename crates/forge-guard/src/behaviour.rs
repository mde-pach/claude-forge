//! Behaviour policies (spec 04.118–04.124): counts of the session's calls per agent, a decision when a count is
//! reached, then a quiet period.
//!
//! No storage here: the caller hands over the agent's [`BehaviourState`] of a policy (only for a call the policy
//! counts, resets or decides, 09.47) and keeps the state the step leaves.

use std::collections::BTreeMap;

use forge_packs::model::guard::{Behaviour, CallMatcher, CallTarget, Quiet, TouchKind};
use forge_packs::model::values::{FilePattern, FilePatterns};
use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::matcher::Holds;
use crate::model::CommandModels;
use crate::touch::{Act, Deed, File};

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
    /// The tool's name, as the host gives it.
    pub tool: &'a str,
    /// What it does.
    pub act: &'a Act<'a>,
    /// The packages an edit adds to a dependency manifest, as `<name>` (04.111 `package-add`); empty otherwise.
    pub adds: &'a [String],
}

/// Whether `file` matches `files` at one of the places it may be: a glob meets its repository path (its path as written
/// when it is outside the repository), a role its files here.
fn names_file(files: &FilePatterns, file: &File, ctx: &Context<'_>) -> bool {
    file.places.iter().any(|place| {
        let rel = forge_core::relpath::relative_to(ctx.root, place);
        let shown = rel.as_deref().unwrap_or(&file.written);
        files.is_match(|e| match e {
            FilePattern::Glob { glob, .. } => glob.is_match(shown),
            FilePattern::Role { role, .. } => rel.as_deref().is_some_and(|r| ctx.world.has_role(r, role)),
        })
    })
}

/// Made only of roles holding no file here: it matches nothing (04.123).
fn inert(files: &FilePatterns, ctx: &Context<'_>) -> bool {
    files.entries().iter().all(|e| match e {
        FilePattern::Glob { .. } => false,
        FilePattern::Role { role, .. } => ctx.world.role_is_empty(role),
    })
}

/// Whether the call matcher `m` holds for `call`.
fn call_holds(m: &CallMatcher, call: &ToolCall<'_>, ctx: &Context<'_>, models: &CommandModels) -> bool {
    if m.files.as_ref().is_some_and(|f| inert(f, ctx)) {
        return false;
    }
    let touched = |file: &File| match m.touch {
        None => true,
        Some(TouchKind::Read) => file.touch.may_read(),
        Some(TouchKind::Change) => file.touch.may_change(),
    };
    let names_one = |of: &dyn Fn(&File) -> bool| {
        let mut files = call.act.files.iter().filter(|file| of(file) && touched(file));
        m.files.as_ref().is_none_or(|f| files.any(|file| names_file(f, file, ctx)))
    };
    match (&m.target, call.act.deed) {
        (CallTarget::Tool(t), _) => t.matches(call.tool) && names_one(&|_| true),
        (CallTarget::Command(c), Deed::Command(line)) => {
            let mut commands = line.commands.iter().enumerate();
            commands.any(|(i, cmd)| c.matches(cmd, line, models) && names_one(&|file| file.command == i))
        }
        (CallTarget::Command(_), _) => false,
    }
}

/// What `call` is to the behaviour `b`, before any state is read; `None`: `b` does not count, reset or decide it, and
/// no state is read (09.47).
pub(crate) fn classify(b: &Behaviour, call: &ToolCall<'_>, ctx: &Context<'_>, models: &CommandModels) -> Option<Class> {
    let holds = |m: &CallMatcher| call_holds(m, call, ctx, models);
    if b.reset.iter().any(holds) {
        return Some(Class::Reset);
    }
    let kind = b.kinds.iter().position(|k| k.calls.iter().any(holds))?;
    Some(Class::Counted(kind, b.decides.as_ref().is_none_or(|ms| ms.iter().any(holds))))
}

/// The call of class `class` against the state `st` at `now`: whether the behaviour `b` decides it, and the state after it.
pub(crate) fn step(b: &Behaviour, class: Class, mut st: BehaviourState, now: Moment) -> (bool, BehaviourState) {
    let decided = match class {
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
    /// Restarts the counts.
    Reset,
    /// Counted as the kind at this index; decided, when true, if it brings a count to its bound.
    Counted(usize, bool),
}

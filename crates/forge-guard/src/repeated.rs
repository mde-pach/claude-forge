//! Policies that count calls (`repeated`, spec 04.118–04.124): counts of the session's calls per agent, a decision when
//! a count is reached, then a quiet period.
//!
//! No storage here: the caller hands over the agent's [`CallCounts`] of a policy (only for a call the policy
//! counts or restarts its counts for, 09.47) and keeps the state the step leaves.

use forge_packs::model::guard::{CallFiles, CallMatcher, CallTarget, Quiet, Repeated, Touches};
use forge_packs::model::values::{FilePattern, FilePatterns};
use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::matcher;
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

/// Until when a policy lets calls through after deciding one (04.122).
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

/// What a session keeps for one policy that counts calls and one agent (09 "call counts").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CallCounts {
    /// The calls counted since the counts last restarted, for each of the policy's counts.
    pub counts: Vec<u32>,
    /// When the last counted call was made.
    pub last: Option<Moment>,
    /// The quiet period.
    pub quiet: QuietUntil,
}

impl CallCounts {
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
            FilePattern::Role { role, within, .. } => rel
                .as_deref()
                .is_some_and(|r| ctx.world.has_role(r, role) && within.as_ref().is_none_or(|glob| glob.is_match(r))),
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
    let touches = |f: &CallFiles, file: &File| {
        let touched = match f.touches {
            Touches::Read => file.touch.may_read(),
            Touches::Edit => file.touch.may_change(),
        };
        touched && !inert(&f.files, ctx) && names_file(&f.files, file, ctx)
    };
    let names_one = |of: &dyn Fn(&File) -> bool| {
        let mut files = call.act.files.iter().filter(|file| of(file));
        m.files.is_empty() || files.any(|file| m.files.iter().any(|f| touches(f, file)))
    };
    match (&m.target, call.act.deed) {
        (CallTarget::Tool(t), _) => t.matches(call.tool) && names_one(&|_| true),
        (CallTarget::Command(c), Deed::Command(line)) => {
            let mut commands = line.commands.iter().enumerate();
            commands.any(|(i, cmd)| matcher::holds(c, cmd, line, models) && names_one(&|file| file.command == i))
        }
        (CallTarget::Command(_), _) => false,
    }
}

/// What `call` is to `repeated`, before any state is read; `None`: it is neither counted nor restarts the counts, and no
/// state is read (09.47).
pub(crate) fn classify(
    repeated: &Repeated,
    call: &ToolCall<'_>,
    ctx: &Context<'_>,
    models: &CommandModels,
) -> Option<Class> {
    let holds = |m: &CallMatcher| call_holds(m, call, ctx, models);
    if repeated.reset_by.iter().any(holds) {
        return Some(Class::Reset);
    }
    repeated.counts.iter().position(|c| c.of.iter().any(holds)).map(Class::Counted)
}

/// The call of class `class` against the state `st` at `now`: whether it is decided, and the state after it.
pub(crate) fn step(repeated: &Repeated, class: Class, mut st: CallCounts, now: Moment) -> (bool, CallCounts) {
    let decided = match class {
        Class::Reset => {
            st.counts.clear();
            false
        }
        Class::Counted(_) if st.is_quiet(now) => false,
        Class::Counted(i) => {
            if let (Some(gap), Some(last)) = (repeated.forget_after, st.last)
                && now > last.after(gap)
            {
                st.counts.clear();
            }
            st.last = Some(now);
            st.counts.resize(repeated.counts.len(), 0);
            st.counts[i] += 1;
            let (n, total) = (st.counts[i], st.counts.iter().sum::<u32>());
            let reached = |bound: Option<u32>, count: u32| bound.is_some_and(|bound| count >= bound);
            let decided = reached(repeated.counts[i].times, n) || reached(repeated.total, total);
            if decided {
                st.counts.clear();
            }
            decided
        }
    };
    if decided {
        st.quiet = match repeated.quiet_for {
            None => st.quiet,
            Some(Quiet::Seconds(s)) => QuietUntil::Moment(now.after(s)),
            Some(Quiet::Session) => QuietUntil::Session,
        };
    }
    (decided, st)
}

/// What a call is to a policy that counts calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// Restarts the counts.
    Reset,
    /// Counted in the count at this index; decided if it brings it, or the total, to its bound.
    Counted(usize),
}

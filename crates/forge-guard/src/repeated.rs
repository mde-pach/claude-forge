//! Policies that count calls (`repeated`, spec 04.118–04.124): counts of the session's calls per agent, a decision when
//! a count is reached, then a quiet time.
//!
//! No storage here: the caller hands over the agent's [`CallCounts`] of a policy (only for a call the policy
//! counts or restarts its counts for, 09.47) and keeps the state the step leaves.

use forge_packs::model::guard::{Call, Repeated};
use serde::{Deserialize, Serialize};

use crate::touch::Act;

/// Seconds without a counted call after which the counts start again (04.120): the calls are no longer in a row.
const IN_A_ROW: u64 = 1000;

/// Seconds a policy lets calls through after deciding one (04.122): the agent was told, and may need the call.
const QUIET: u64 = 120;

/// A moment, in milliseconds since the Unix epoch (from the caller's clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Moment(pub u64);

impl Moment {
    /// `seconds` later.
    pub fn after(self, seconds: u64) -> Moment {
        Moment(self.0.saturating_add(seconds.saturating_mul(1000)))
    }
}

/// What a session keeps for one policy that counts calls and one agent (09 "call counts").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CallCounts {
    /// The calls counted since the counts last restarted, for each of the policy's counts.
    pub counts: Vec<u32>,
    /// When the last counted call was made.
    pub last: Option<Moment>,
    /// Until when calls go through after one was decided.
    pub quiet_until: Option<Moment>,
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

/// What a call is to `repeated`, before any state is read, `holds` telling whether it is one a policy names; `None`: it is
/// neither counted nor restarts the counts, and no state is read (09.47).
pub(crate) fn classify(repeated: &Repeated, holds: impl Fn(&Call) -> bool) -> Option<Class> {
    if repeated.reset_by.iter().any(&holds) {
        return Some(Class::Reset);
    }
    repeated.counts.iter().position(|c| c.of.iter().any(&holds)).map(Class::Counted)
}

/// The call of class `class` against the state `st` at `now`: whether it is decided, and the state after it.
pub(crate) fn step(repeated: &Repeated, class: Class, mut st: CallCounts, now: Moment) -> (bool, CallCounts) {
    let decided = match class {
        Class::Reset => {
            st.counts.clear();
            false
        }
        Class::Counted(_) if st.quiet_until.is_some_and(|until| now < until) => false,
        Class::Counted(i) => {
            if st.last.is_some_and(|last| now > last.after(IN_A_ROW)) {
                st.counts.clear();
            }
            st.last = Some(now);
            st.counts.resize(repeated.counts.len(), 0);
            st.counts[i] += 1;
            let (n, total) = (st.counts[i], st.counts.iter().sum::<u32>());
            let decided = n >= repeated.counts[i].times || repeated.total.is_some_and(|bound| total >= bound);
            if decided {
                st.counts.clear();
                st.quiet_until = Some(now.after(QUIET));
            }
            decided
        }
    };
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

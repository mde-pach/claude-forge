//! The active policies, compiled, and the decision on a tool call (spec 04.87–04.124, 09.41).
//!
//! Every active policy that judges a call decides it on its own: within a policy its deny entries before its ask
//! entries, the first that holds giving the reason; across policies, [`precedence`](crate::precedence).

use std::collections::BTreeMap;

use forge_core::ids::RuleId;
use forge_packs::Saved;
use forge_packs::model::guard::{Entry, Judges, Repeated, Run};
use forge_packs::model::permission::{Decision, PermissionRule, RuleTool};

use crate::answer::{Origin, Reason, Verdict};
use crate::context::Context;
use crate::decider::{self, Inputs};
use crate::line::{Line, SimpleCommand};
use crate::matcher;
use crate::model::CommandModels;
use crate::permission::covers;
use crate::repeated::{self, CallCounts, Class, Moment, ToolCall};
use crate::touch::Deed;

/// Which permissions the guard decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permissions {
    /// Not those Claude Code decides from its settings (`via: settings`), but on files for a server's tool (PreToolUse,
    /// 04.94, 04.97).
    Hooked,
    /// Every one: what the call's answer would be with the settings applied too (`forge explain`, policy tests).
    All,
}

/// One agent's counts of each policy that counts calls (none: nothing counted, 04.118).
pub type AgentCounts = BTreeMap<RuleId, CallCounts>;

/// A call as every active policy judges it, before any count is read: the verdicts that need none, and the step of
/// each policy that counts it (04.118).
#[derive(Debug)]
pub struct Judged<'g> {
    verdicts: Vec<Verdict>,
    steps: Vec<Step<'g>>,
}

/// What a call is to one policy that counts it, or restarts its counts for it.
#[derive(Debug)]
struct Step<'g> {
    policy: &'g RuleId,
    judges: &'g Judges,
    repeated: &'g Repeated,
    class: Class,
}

impl Judged<'_> {
    /// Whether a policy counts the call: counts are read for no other call (09.47).
    pub fn counts(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Counts the call in `states` at `now`: the one transition of the agent's counts. What each decides comes
    /// from the state it finds there, so a caller that holds the states while it counts has every call counted, and
    /// decided, once (04.118, 04.119).
    pub fn count(&self, states: &mut AgentCounts, now: Moment) -> Vec<Verdict> {
        let mut verdicts = Vec::new();
        for Step { policy, judges, repeated, class } in &self.steps {
            let state = states.remove(*policy).unwrap_or_default();
            let (decided, after) = repeated::step(repeated, *class, state, now);
            if after != CallCounts::default() {
                states.insert((*policy).clone(), after);
            }
            if decided {
                verdicts.push(verdict(policy, judges, (repeated.decision, Reason::new(judges.description.clone()))));
            }
        }
        verdicts
    }

    /// Every policy's verdict, with those counting the call gave.
    pub fn verdicts(self, counted: Vec<Verdict>) -> Vec<Verdict> {
        let mut verdicts = self.verdicts;
        verdicts.extend(counted);
        verdicts
    }
}

/// The verdict of the policy `id` on a call it decides.
fn verdict(id: &RuleId, judges: &Judges, (decision, reason): (Decision, Reason)) -> Verdict {
    Verdict { decision, origin: Origin::Item(id.clone()), reason, review: judges.review.clone() }
}

/// The guard: the command models and what the active policies judge calls by.
#[derive(Debug, Clone)]
pub struct Guard {
    models: CommandModels,
    policies: BTreeMap<RuleId, Saved<Judges>>,
    permissions: Permissions,
}

impl Guard {
    /// The guard of the active `policies` (decided by the caller: activation and `forge.yaml`) with `models`.
    pub fn new<'a>(
        models: CommandModels,
        policies: impl IntoIterator<Item = (&'a RuleId, &'a Saved<Judges>)>,
        permissions: Permissions,
    ) -> Guard {
        let policies = policies.into_iter().map(|(id, judges)| (id.clone(), judges.clone())).collect();
        Guard { models, policies, permissions }
    }

    /// `call` as every active policy judges it (04.90): the policies that count calls decide once they counted it.
    pub fn judge(&self, call: &ToolCall<'_>, ctx: &Context<'_>) -> Judged<'_> {
        let mut judged = Judged { verdicts: Vec::new(), steps: Vec::new() };
        for (policy, judges) in &self.policies {
            let found = self.controls(judges, call, ctx);
            judged.verdicts.extend(found.map(|found| verdict(policy, judges, found)));
            if let Some(repeated) = &judges.repeated
                && let Some(class) = repeated::classify(repeated, call, ctx, &self.models)
            {
                judged.steps.push(Step { policy, judges, repeated, class });
            }
        }
        judged
    }

    /// The decision of a policy's entries on `call`: its deny entries, then its ask entries; the first that holds.
    fn controls(&self, p: &Judges, call: &ToolCall<'_>, ctx: &Context<'_>) -> Option<(Decision, Reason)> {
        [Decision::Deny, Decision::Ask].into_iter().find_map(|decision| {
            let found = p.entries(decision).iter().find_map(|entry| self.holds(entry, decision, call, ctx))?;
            let text = found.reason.unwrap_or_else(|| p.description.clone());
            Some((decision, Reason { text, detail: found.detail }))
        })
    }

    /// Whether an entry that decides `decision` holds for `call`: what its decider found (nothing more without one).
    fn holds(
        &self,
        entry: &Entry,
        decision: Decision,
        call: &ToolCall<'_>,
        ctx: &Context<'_>,
    ) -> Option<decider::Found> {
        let held = match (entry, &call.act.deed) {
            (Entry::Calls(calls), _) => {
                calls.rules.iter().any(|r| self.decides(r, calls.settings, call) && covers(r, decision, call, ctx))
            }
            (Entry::Command(command), Deed::Command(line)) => {
                line.commands.iter().any(|c| matcher::holds(command, c, line, &self.models))
            }
            (Entry::Run(run), Deed::Command(line)) => return self.run(run, line, ctx),
            (Entry::Run(run), _) => return decider::edited(run, call.adds),
            (Entry::Command(_), _) => false,
        };
        held.then_some(decider::Found { reason: None, detail: None })
    }

    /// Whether `rule` is the guard's to decide on `call`: Claude Code decides those in its `settings`, but matches none on
    /// a file against a server's tool (04.97).
    fn decides(&self, rule: &PermissionRule, settings: bool, call: &ToolCall<'_>) -> bool {
        self.permissions == Permissions::All
            || !settings
            || (matches!(call.act.deed, Deed::Served(_)) && matches!(rule.tool(), RuleTool::File(_)))
    }

    /// What a decider finds in the commands of `line` it judges (04.109).
    fn run(&self, run: &Run, line: &Line, ctx: &Context<'_>) -> Option<decider::Found> {
        let judged = |c: &&SimpleCommand| {
            run.commands.is_empty() || run.commands.iter().any(|m| matcher::holds(m, c, line, &self.models))
        };
        let commands: Vec<&SimpleCommand> = line.commands.iter().filter(judged).collect();
        if commands.is_empty() && !run.commands.is_empty() {
            return None;
        }
        decider::run(run, &Inputs { line, commands: &commands, models: &self.models, ctx })
    }
}

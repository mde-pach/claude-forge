//! The active policies, compiled, and the decision on a tool call (spec 04.87–04.124, 09.41).
//!
//! Every active policy that judges a call decides it on its own: within a policy its deny cases before its ask
//! cases, the first that holds giving the reason; across policies, [`precedence`](crate::precedence).

use std::collections::BTreeMap;

use forge_core::ids::RuleId;
use forge_packs::Saved;
use forge_packs::model::guard::{Call, Case, Holder, Judges, Repeated, Run};
use forge_packs::model::permission::{Decision, PermissionRule, RuleTool};

use crate::answer::{Origin, Reason, Verdict};
use crate::context::Context;
use crate::decider::{self, Inputs};
use crate::line::{Line, SimpleCommand};
use crate::matcher;
use crate::model::CommandModels;
use crate::permission::{AskedFor, covers, touches_one};
use crate::repeated::{self, CallCounts, Class, Moment, ToolCall};
use crate::touch::{Deed, File, Named};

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
        let made = Made { call, ctx, models: &self.models };
        for (policy, judges) in &self.policies {
            let found = self.controls(policy, judges, &made);
            judged.verdicts.extend(found.map(|found| verdict(policy, judges, found)));
            if let Some(repeated) = &judges.repeated
                && let Some(class) = repeated::classify(repeated, |told| made.is(told, AskedFor::Count))
            {
                judged.steps.push(Step { policy, judges, repeated, class });
            }
        }
        judged
    }

    /// The decision of the cases of the policy `id` on `call`: its deny cases, then its ask cases; the first that holds.
    fn controls(&self, id: &RuleId, p: &Judges, made: &Made<'_>) -> Option<(Decision, Reason)> {
        [Decision::Deny, Decision::Ask].into_iter().find_map(|decision| {
            let found = p.cases(decision).iter().find_map(|case| self.holds(id, case, decision, made))?;
            let text = found.reason.unwrap_or_else(|| p.description.clone());
            Some((decision, Reason { text, detail: found.detail }))
        })
    }

    /// Whether a case of the policy `id` that decides `decision` holds for the call `made`: what Forge's own code found, or
    /// the reason the case says.
    fn holds(&self, id: &RuleId, case: &Case, decision: Decision, made: &Made<'_>) -> Option<decider::Found> {
        let asked = AskedFor::Decision(decision);
        let (held, says) = match case {
            Case::Call { holder, says } => (
                match &**holder {
                    Holder::Forge(call) => made.is(call, asked),
                    Holder::ClaudeCode(rules) => {
                        rules.iter().any(|r| self.decides(r, made.call) && covers(r, asked, made.call, made.ctx))
                    }
                },
                says,
            ),
            Case::Run(run) => {
                return match made.call.act.deed {
                    Deed::Command(line) => self.run(id, run, (line, asked), made),
                    _ => decider::edited(run, made.call.adds),
                };
            }
        };
        held.then(|| decider::Found { reason: says.clone(), detail: None })
    }

    /// Whether `rule`, which Claude Code holds in its settings, is the guard's to decide on `call`: Claude Code matches none
    /// on a file against a server's tool (04.97).
    fn decides(&self, rule: &PermissionRule, call: &ToolCall<'_>) -> bool {
        self.permissions == Permissions::All
            || (matches!(call.act.deed, Deed::Served(_)) && matches!(rule.tool(), RuleTool::File(_)))
    }

    /// What Forge's own code finds in the commands of `line` it judges (04.109).
    fn run(&self, id: &RuleId, run: &Run, (line, asked): (&Line, AskedFor), made: &Made<'_>) -> Option<decider::Found> {
        let judged = |i: usize| run.of.is_empty() || run.of.iter().any(|call| made.runs(call, line, i, asked));
        let commands: Vec<&SimpleCommand> =
            line.commands.iter().enumerate().filter(|(i, _)| judged(*i)).map(|(_, c)| c).collect();
        if commands.is_empty() && !run.of.is_empty() {
            return None;
        }
        let pack = id.pack();
        decider::run(
            run,
            &Inputs { line, commands: &commands, models: &self.models, ctx: made.ctx, pack: pack.as_ref() },
        )
    }
}

/// A call the agent makes, as every way a policy tells one is asked of it.
struct Made<'a> {
    call: &'a ToolCall<'a>,
    ctx: &'a Context<'a>,
    models: &'a CommandModels,
}

impl Made<'_> {
    /// Whether it is the `told` call (04.123): all that is given holds, on one command of the line when one is given.
    fn is(&self, told: &Call, asked: AskedFor) -> bool {
        if !(told.tools.is_empty() || told.tools.iter().any(|t| covers(t, asked, self.call, self.ctx))) {
            return false;
        }
        match self.call.act.deed {
            _ if told.commands.is_empty() => {
                // a file a command only names as a word is judged with that command; a counted tool names no word
                let named = |file: &File| file.named == Named::File;
                told.files.is_empty() || touches_one(&told.files, self.call.act, asked, self.ctx, named)
            }
            Deed::Command(line) => (0..line.commands.len()).any(|i| self.runs(told, line, i, asked)),
            _ => false,
        }
    }

    /// Whether the command `i` of `line` is one `told` gives, on its files.
    fn runs(&self, told: &Call, line: &Line, i: usize, asked: AskedFor) -> bool {
        told.commands.iter().any(|c| matcher::holds(c, &line.commands[i], line, self.models))
            && (told.files.is_empty()
                || touches_one(&told.files, self.call.act, asked, self.ctx, |file| file.command == i))
    }
}

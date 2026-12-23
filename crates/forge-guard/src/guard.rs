//! The active policies, compiled, and the decision on a tool call (spec 04.87–04.124, 09.41).
//!
//! Every active policy that judges a call decides it on its own: within a policy its deny entries before its ask
//! entries, the first that holds giving the reason; across policies, [`precedence`].

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::ids::RuleId;
use forge_packs::Saved;
use forge_packs::model::guard::Behaviour;
use forge_packs::model::items::{Guard as CommandGuard, Judges, Via};
use forge_packs::model::permission::Decision;
use forge_packs::model::permission::PermissionRule;

use crate::answer::{Answer, Origin, Reason, Verdict, precedence};
use crate::behaviour::{self as behaviours, Act, BehaviourState, Class, Moment, ToolCall};
use crate::context::Context;
use crate::decider::{self, Inputs};
use crate::line::{Line, SimpleCommand, Start};
use crate::matcher::Holds;
use crate::model::CommandModels;
use crate::permission::{PermissionCall, covers};

/// Which permissions the guard decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permissions {
    /// Only `via: hook` ones: Claude Code decides the others from its settings (PreToolUse, 04.94).
    Hooked,
    /// Every one: what the call's answer would be with the settings applied too (`forge explain`, policy tests).
    All,
}

/// One agent's state of each behaviour policy (none: the default state, 04.118).
pub type BehaviourStates = BTreeMap<RuleId, BehaviourState>;

/// A call as every active policy judges it, before any count is read: the verdicts that need none, and the step of
/// each behaviour the call touches (04.118).
#[derive(Debug)]
pub struct Judged<'g> {
    verdicts: Vec<Verdict>,
    steps: Vec<Step<'g>>,
}

/// What a call is to one behaviour policy that it touches.
#[derive(Debug)]
struct Step<'g> {
    policy: &'g RuleId,
    judges: &'g Judges,
    behaviour: &'g Behaviour,
    class: Class,
}

impl Judged<'_> {
    /// Whether the call touches a behaviour: its counts are read for no other call (09.47).
    pub fn counts(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Counts the call in `states` at `now`: the one transition of the agent's behaviours. What each decides comes
    /// from the state it finds there, so a caller that holds the states while it counts has every call counted, and
    /// decided, once (04.118, 04.119).
    pub fn count(&self, states: &mut BehaviourStates, now: Moment) -> Vec<Verdict> {
        let mut verdicts = Vec::new();
        for Step { policy, judges, behaviour, class } in &self.steps {
            let state = states.remove(*policy).unwrap_or_default();
            let (decided, after) = behaviours::step(behaviour, *class, state, now);
            if after != BehaviourState::default() {
                states.insert((*policy).clone(), after);
            }
            if decided {
                let text = behaviour.reason.clone().unwrap_or_else(|| judges.description.clone());
                verdicts.push(verdict(policy, judges, (behaviour.decision, Reason::new(text))));
            }
        }
        verdicts
    }

    /// The decision, with what counting the call decided.
    pub fn decision(self, counted: Vec<Verdict>) -> CallDecision {
        let mut verdicts = self.verdicts;
        verdicts.extend(counted);
        verdicts.sort_by(|a, b| a.origin.cmp(&b.origin));
        CallDecision { answer: precedence(verdicts.iter().cloned()), verdicts }
    }
}

/// The decision on a call: the combined answer and every policy's verdict.
#[derive(Debug, Clone)]
pub struct CallDecision {
    /// The answer (04.90).
    pub answer: Answer,
    /// Each deciding policy's verdict, in id order.
    pub verdicts: Vec<Verdict>,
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

    /// The command models.
    pub fn models(&self) -> &CommandModels {
        &self.models
    }

    /// Parses a command line run from `cwd` (04.98–04.108).
    pub fn parse(&self, text: &str, cwd: &Path, home: Option<&Path>) -> Line {
        Line::parse(text, &self.models, &Start { cwd: cwd.to_path_buf(), home: home.map(Path::to_path_buf) })
    }

    /// `call` as every active policy judges it (04.90): the policies that count calls decide once they counted it.
    pub fn judge(&self, call: &ToolCall<'_>, ctx: &Context<'_>) -> Judged<'_> {
        let mut judged = Judged { verdicts: Vec::new(), steps: Vec::new() };
        for (policy, judges) in &self.policies {
            let found = self.controls(judges, call, ctx);
            judged.verdicts.extend(found.map(|found| verdict(policy, judges, found)));
            if let Some(behaviour) = &judges.behaviour
                && let Some(class) = behaviours::classify(behaviour, call, ctx, &self.models)
            {
                judged.steps.push(Step { policy, judges, behaviour, class });
            }
        }
        judged
    }

    /// The decision of a policy's permissions and guards on `call`: its deny entries, then its ask entries; the first that holds.
    fn controls(&self, p: &Judges, call: &ToolCall<'_>, ctx: &Context<'_>) -> Option<(Decision, Reason)> {
        let judged = |via: Via| self.permissions == Permissions::All || via == Via::Hook;
        for want in [Decision::Deny, Decision::Ask] {
            for x in p.permissions.iter().filter(|x| x.decision == want && judged(x.via)) {
                if permission_holds(&x.rule, call, ctx) {
                    return Some((want, Reason::new(x.reason.clone().unwrap_or_else(|| p.description.clone()))));
                }
            }
            let Act::Command(line) = &call.act else {
                // 04.111: `package-add` alone also judges an edit that adds packages to a dependency manifest
                let adding = (p.guards.iter()).find(|g| {
                    g.decision == want && g.commands.is_none() && g.decider.as_deref() == Some("package-add")
                });
                if let (Some(g), false) = (adding, call.adds.is_empty()) {
                    let text = g.reason.clone().unwrap_or_else(|| p.description.clone());
                    let names: Vec<&str> = call.adds.iter().map(String::as_str).collect();
                    let detail = format!("it adds {}", forge_core::text::and_list(&names));
                    return Some((want, Reason { text, detail: Some(detail) }));
                }
                continue;
            };
            for g in p.guards.iter().filter(|g| g.decision == want) {
                if let Some(found) = self.guard_holds(g, line, ctx) {
                    let text = found.reason.or_else(|| g.reason.clone()).unwrap_or_else(|| p.description.clone());
                    return Some((want, Reason { text, detail: found.detail }));
                }
            }
        }
        None
    }

    /// Whether a guard entry holds for `line` (04.109): what its decider found (no detail without one).
    fn guard_holds(&self, g: &CommandGuard, line: &Line, ctx: &Context<'_>) -> Option<decider::Found> {
        let matched: Vec<&SimpleCommand> = match &g.commands {
            Some(ms) => line.commands.iter().filter(|c| ms.iter().any(|m| m.matches(c, line, &self.models))).collect(),
            None => line.commands.iter().collect(),
        };
        if g.commands.is_some() && matched.is_empty() {
            return None;
        }
        match &g.decider {
            Some(name) => {
                decider::run(name, g.fact.as_ref(), &Inputs { line, commands: &matched, models: &self.models, ctx })
            }
            None => Some(decider::Found { reason: None, detail: None }),
        }
    }
}

/// Whether a permission rule covers the call.
fn permission_holds(rule: &PermissionRule, call: &ToolCall<'_>, ctx: &Context<'_>) -> bool {
    match &call.act {
        Act::Files(tool, paths) => paths.iter().any(|p| {
            let abs = ctx.absolute(p);
            covers(rule, PermissionCall::File(*tool, &abs.to_string_lossy()), ctx.root, ctx.home)
        }),
        Act::Command(line) => covers(rule, PermissionCall::Command(call.tool, line), ctx.root, ctx.home),
        Act::Other(arg) => covers(rule, PermissionCall::Other(call.tool, *arg), ctx.root, ctx.home),
    }
}

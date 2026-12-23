//! The active policies, compiled, and the decision on a tool call (spec 04.87–04.124, 09.41).
//!
//! Every active policy that judges a call decides it on its own: within a policy its deny entries before its ask
//! entries, the first that holds giving the reason; across policies, [`precedence`].

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::ids::RuleId;
use forge_packs::model::guard::{Behaviour, CommandMatcher};
use forge_packs::model::items::{DeciderRef, Decision, Policy, PolicyBody, Via};

use crate::answer::{Answer, Origin, Reason, Verdict, precedence};
use crate::behaviour::{self as behaviours, Act, BehaviourState, Class, Moment, ToolCall};
use crate::context::Context;
use crate::decider::{self, Inputs};
use crate::error::{GuardError, Problem};
use crate::line::{Line, SimpleCommand, Start};
use crate::matcher::Holds;
use crate::model::CommandModels;
use crate::permission::{PermissionCall, PermissionRule};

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
    policy: &'g Compiled,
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
        for Step { policy, behaviour, class } in &self.steps {
            let state = states.remove(&policy.id).unwrap_or_default();
            let (decided, after) = behaviours::step(behaviour, *class, state, now);
            if after != BehaviourState::default() {
                states.insert(policy.id.clone(), after);
            }
            if decided {
                let text = behaviour.reason.clone().unwrap_or_else(|| policy.description.clone());
                verdicts.push(policy.verdict(behaviour.decision, Reason::new(text)));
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

#[derive(Debug, Clone)]
struct HookPermission {
    decision: Decision,
    rule: PermissionRule,
    reason: Option<String>,
}

#[derive(Debug, Clone)]
struct CompiledGuard {
    decision: Decision,
    /// Absent: every command of the line.
    commands: Option<Vec<CommandMatcher>>,
    /// Absent: matching is enough.
    decider: Option<DeciderRef>,
    reason: Option<String>,
}

#[derive(Debug, Clone)]
enum Body {
    Controls { permissions: Vec<HookPermission>, guards: Vec<CompiledGuard> },
    Behaviour(Box<Behaviour>),
}

#[derive(Debug, Clone)]
struct Compiled {
    id: RuleId,
    description: String,
    review: Option<String>,
    body: Body,
}

impl Compiled {
    fn verdict(&self, decision: Decision, reason: Reason) -> Verdict {
        Verdict { decision, origin: Origin::Item(self.id.clone()), reason, review: self.review.clone() }
    }
}

/// The guard: the command models and the active policies, compiled once.
#[derive(Debug, Clone)]
pub struct Guard {
    models: CommandModels,
    policies: Vec<Compiled>,
}

impl Guard {
    /// Compiles the active `policies` (decided by the caller: activation and `forge.yaml`) with `models`.
    pub fn new<'a>(
        models: CommandModels,
        policies: impl IntoIterator<Item = &'a Policy>,
        permissions: Permissions,
    ) -> Result<Guard, GuardError> {
        let mut compiled = Vec::new();
        for p in policies {
            let err = |problem: Problem| GuardError::Policy { policy: p.id.clone(), problem };
            let body = match &p.body {
                PolicyBody::Behaviour(b) => Body::Behaviour(Box::new(b.clone())),
                PolicyBody::Controls { permissions: perms, guards, .. } => {
                    let mut hooked = Vec::new();
                    for (i, x) in perms.iter().enumerate() {
                        if permissions == Permissions::Hooked && x.via != Via::Hook {
                            continue;
                        }
                        let rule = PermissionRule::parse(&format!("/permissions/{i}/rule"), &x.rule).map_err(err)?;
                        hooked.push(HookPermission { decision: x.decision, rule, reason: x.reason.clone() });
                    }
                    let guards = guards
                        .iter()
                        .map(|g| CompiledGuard {
                            decision: g.decision,
                            commands: g.commands.clone(),
                            decider: g.decider.clone(),
                            reason: g.reason.clone(),
                        })
                        .collect();
                    Body::Controls { permissions: hooked, guards }
                }
            };
            compiled.push(Compiled {
                id: p.id.clone(),
                description: p.description.clone(),
                review: p.review.clone(),
                body,
            });
        }
        compiled.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Guard { models, policies: compiled })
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
        for policy in &self.policies {
            match &policy.body {
                Body::Controls { .. } => {
                    let found = self.controls(policy, call, ctx);
                    judged.verdicts.extend(found.map(|(decision, reason)| policy.verdict(decision, reason)));
                }
                Body::Behaviour(behaviour) => {
                    if let Some(class) = behaviours::classify(behaviour, call, ctx, &self.models) {
                        judged.steps.push(Step { policy, behaviour, class });
                    }
                }
            }
        }
        judged
    }

    /// A controls policy's own decision on `call`: its deny entries, then its ask entries; the first that holds.
    fn controls(&self, p: &Compiled, call: &ToolCall<'_>, ctx: &Context<'_>) -> Option<(Decision, Reason)> {
        let Body::Controls { permissions, guards } = &p.body else {
            return None;
        };
        for want in [Decision::Deny, Decision::Ask] {
            for x in permissions.iter().filter(|x| x.decision == want) {
                if permission_holds(&x.rule, call, ctx) {
                    return Some((want, Reason::new(x.reason.clone().unwrap_or_else(|| p.description.clone()))));
                }
            }
            let Act::Command(line) = &call.act else {
                // 04.111: `package-add` alone also judges an edit that adds packages to a dependency manifest
                let adding = guards.iter().filter(|g| g.decision == want).find(|g| {
                    g.commands.is_none() && g.decider.as_ref().is_some_and(|d| d.decider.as_str() == "package-add")
                });
                if let (Some(g), false) = (adding, call.adds.is_empty()) {
                    let text = g.reason.clone().unwrap_or_else(|| p.description.clone());
                    let names: Vec<&str> = call.adds.iter().map(String::as_str).collect();
                    let detail = format!("it adds {}", forge_core::text::and_list(&names));
                    return Some((want, Reason { text, detail: Some(detail) }));
                }
                continue;
            };
            for g in guards.iter().filter(|g| g.decision == want) {
                if let Some(found) = self.guard_holds(g, line, ctx) {
                    let text = found.reason.or_else(|| g.reason.clone()).unwrap_or_else(|| p.description.clone());
                    return Some((want, Reason { text, detail: found.detail }));
                }
            }
        }
        None
    }

    /// Whether a guard entry holds for `line` (04.109): what its decider found (no detail without one).
    fn guard_holds(&self, g: &CompiledGuard, line: &Line, ctx: &Context<'_>) -> Option<decider::Found> {
        let matched: Vec<&SimpleCommand> = match &g.commands {
            Some(ms) => line.commands.iter().filter(|c| ms.iter().any(|m| m.matches(c, line, &self.models))).collect(),
            None => line.commands.iter().collect(),
        };
        if g.commands.is_some() && matched.is_empty() {
            return None;
        }
        match &g.decider {
            Some(d) => decider::run(d, &Inputs { line, commands: &matched, models: &self.models, ctx }),
            None => Some(decider::Found { reason: None, detail: None }),
        }
    }
}

/// Whether a permission rule covers the call.
fn permission_holds(rule: &PermissionRule, call: &ToolCall<'_>, ctx: &Context<'_>) -> bool {
    match &call.act {
        Act::Files(tool, paths) => paths.iter().any(|p| {
            let abs = ctx.absolute(p);
            rule.matches(PermissionCall::File(*tool, &abs.to_string_lossy()), ctx.root, ctx.home)
        }),
        Act::Command(line) => rule.matches(PermissionCall::Command(call.tool, line), ctx.root, ctx.home),
        Act::Other(arg) => rule.matches(PermissionCall::Other(call.tool, *arg), ctx.root, ctx.home),
    }
}

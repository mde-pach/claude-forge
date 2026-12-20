//! The active policies, compiled, and the decision on a tool call (spec 04.87–04.124, 09.41).
//!
//! Every active policy that judges a call decides it on its own: within a policy its deny entries before its ask
//! entries, the first that holds giving the reason; across policies, [`precedence`].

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

/// The agent's behaviour states, read only for the policies a call touches (09.47). Implemented by the caller.
pub trait BehaviourCounts {
    /// The state of `policy` for the calling agent (default when there is none).
    fn state(&self, policy: &RuleId) -> BehaviourState;
}

/// No state recorded: a fresh session.
#[derive(Debug, Clone, Copy, Default)]
pub struct FreshSession;

impl BehaviourCounts for FreshSession {
    fn state(&self, _: &RuleId) -> BehaviourState {
        BehaviourState::default()
    }
}

/// A behaviour state to record for the calling agent (the default state: forget it): the call's step, which
/// [`Guard::after`] takes again on the state as it is when it is recorded, so two calls at once both count (09.107).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BehaviourEffect {
    /// The behaviour policy.
    pub policy: RuleId,
    /// Its state after the call, from the state the decision read.
    pub state: BehaviourState,
    class: Class,
    now: Moment,
}

/// The decision on a call: the combined answer, every policy's verdict, and the states to record.
#[derive(Debug, Clone)]
pub struct CallDecision {
    /// The answer (04.90).
    pub answer: Answer,
    /// Each deciding policy's verdict, in id order.
    pub verdicts: Vec<Verdict>,
    /// The behaviour states that changed.
    pub effects: Vec<BehaviourEffect>,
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

    /// Whether some active policy is a behaviour: a caller with none need not keep counts.
    pub fn has_behaviours(&self) -> bool {
        self.policies.iter().any(|p| matches!(p.body, Body::Behaviour(_)))
    }

    /// The state of `effect`'s policy after its call, from `state`, the state as it is now: the step the decision took,
    /// taken again (`effect.state` when nothing changed since the decision read it).
    pub fn after(&self, effect: &BehaviourEffect, state: &BehaviourState) -> BehaviourState {
        match self.policies.iter().find(|p| p.id == effect.policy).map(|p| &p.body) {
            Some(Body::Behaviour(b)) => behaviours::step(b, effect.class, state, effect.now).1,
            _ => effect.state.clone(),
        }
    }

    /// The decision of every active policy on `call` at `now`, combined (04.90). Behaviour states are read from
    /// `counts` only for the policies the call touches; the states that change come back as effects.
    pub fn decide(
        &self,
        call: &ToolCall<'_>,
        ctx: &Context<'_>,
        counts: &dyn BehaviourCounts,
        now: Moment,
    ) -> CallDecision {
        let mut verdicts = Vec::new();
        let mut effects = Vec::new();
        for p in &self.policies {
            let found = match &p.body {
                Body::Controls { .. } => self.controls(p, call, ctx),
                Body::Behaviour(behaviour) => {
                    let class = behaviours::classify(behaviour, call, ctx, &self.models);
                    if class == Class::Untouched {
                        continue;
                    }
                    let before = counts.state(&p.id);
                    let (decided, after) = behaviours::step(behaviour, class, &before, now);
                    if after != before {
                        effects.push(BehaviourEffect { policy: p.id.clone(), state: after, class, now });
                    }
                    decided.then(|| {
                        let text = behaviour.reason.clone().unwrap_or_else(|| p.description.clone());
                        (behaviour.decision, Reason::new(text))
                    })
                }
            };
            if let Some((decision, reason)) = found {
                verdicts.push(Verdict {
                    decision,
                    origin: Origin::Item(p.id.clone()),
                    reason,
                    review: p.review.clone(),
                });
            }
        }
        CallDecision { answer: precedence(verdicts.iter().cloned()), verdicts, effects }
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

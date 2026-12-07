//! A policy file (spec 04): a behaviour, or permissions, guards and sandbox entries; and the sandbox keys policies
//! set together.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ids::{PackId, RuleId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::{Builtin, kind};
use crate::model::condition::Site;
use crate::model::items::{
    DeciderRef, Decision, FileTool, Guard, Level, Pack, Policy, PolicyBody, SandboxEntry, SandboxValue, Via,
};
use crate::wire::policy as wp;

pub(super) fn policy(id: RuleId, f: &Found, w: wp::PolicyFile, ctx: &mut Ctx<'_>) -> Option<Policy> {
    let file = &f.file.file.clone();
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Policy);
    let controls = w.permissions.is_some() || w.guards.is_some() || w.sandbox.is_some();
    let body = match (&w.behaviour, controls) {
        (Some(b), false) => {
            if b.kinds.is_empty() {
                ctx.issues.error(
                    file,
                    "/behaviour",
                    "a behaviour counts calls (count) or decides calls (decides) (resolution 94)",
                );
            }
            PolicyBody::Behaviour(b.clone())
        }
        (None, true) => self::controls(&w, f, ctx),
        _ => {
            ctx.issues.error(
                file,
                "",
                "a policy holds permissions, guards or sandbox, or a behaviour alone (02 item shape)",
            );
            return None;
        }
    };
    if w.review.is_some() && !asks(&body) {
        ctx.issues.error(file, "/review", "review is accepted only on a policy with an ask (04.92)");
    }
    let sandbox_only = matches!(&body, PolicyBody::Controls { permissions, guards, .. } if permissions.is_empty() && guards.is_empty());
    let tests = w.tests.unwrap_or_default();
    if tests.matching.is_empty() && tests.not_matching.is_empty() && !sandbox_only {
        ctx.issues.error(file, "", "a policy has tests, unless it is made only of sandbox entries (04.125)");
    }
    Some(Policy {
        id,
        provenance: f.provenance(),
        description: w.description,
        when,
        review: w.review,
        body,
        os_notes: w.os_notes.unwrap_or_default(),
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect(),
    })
}

/// Whether a policy asks: its behaviour, or one of its permissions or guards.
fn asks(body: &PolicyBody) -> bool {
    match body {
        PolicyBody::Behaviour(b) => b.decision == Decision::Ask,
        PolicyBody::Controls { permissions, guards, .. } => {
            permissions.iter().any(|p| p.decision == Decision::Ask)
                || guards.iter().any(|g| g.decision == Decision::Ask)
        }
    }
}

/// A policy's permissions, guards and sandbox entries.
fn controls(w: &wp::PolicyFile, f: &Found, ctx: &mut Ctx<'_>) -> PolicyBody {
    let file = &f.file.file;
    let permissions = w.permissions.clone().unwrap_or_default();
    for (i, p) in permissions.iter().enumerate() {
        let tool = p.rule.split_once('(').map_or(p.rule.as_str(), |(t, _)| t);
        if p.via == Via::Hook && tool.parse::<FileTool>().is_err() {
            ctx.issues.error(
                file,
                ptr(&ptr("/permissions", i), "rule"),
                format!(
                    "a via: hook permission names a file tool ({}), not {tool} (04.95)",
                    <FileTool as strum::VariantNames>::VARIANTS.join(", ")
                ),
            );
        }
        if p.via == Via::Settings && p.reason.is_some() {
            ctx.issues.error(file, ptr(&ptr("/permissions", i), "reason"), "reason is given only via: hook (04.95)");
        }
    }
    let guards = w.guards.iter().flatten().enumerate().filter_map(|(i, g)| guard(g, ptr("/guards", i), file, ctx));
    let guards = guards.collect();
    let sandbox = w.sandbox.iter().flatten().enumerate();
    let sandbox = sandbox.filter_map(|(i, s)| sandbox_entry(s, ptr("/sandbox", i), f, ctx)).collect();
    PolicyBody::Controls { permissions, guards, sandbox }
}

/// One guard: a command, a decider of its decision, or both.
fn guard(g: &wp::Guard, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Guard> {
    let commands = g.command.clone().map(crate::wire::OneOrMany::into_vec);
    let decider = match &g.decider {
        Some(name) => Some(decider(name, g, &p, file, ctx)?),
        None => None,
    };
    if commands.is_none() && decider.is_none() {
        ctx.issues.error(file, p, "a guard gives command, decider or both");
        return None;
    }
    Some(Guard { decision: g.decision, commands, decider, reason: g.reason.clone() })
}

/// A guard's decider: an engine decider of the guard's decision, given a fact when it reads one (04.111, 04.114).
fn decider(name: &str, g: &wp::Guard, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<DeciderRef> {
    let Some(d) = ctx.builtin(name, false) else {
        ctx.issues.error(file, ptr(p, "decider"), format!("no decider {name} (04.111)"));
        return None;
    };
    let Builtin::Decider { decision, reads_fact } = d.builtin() else { return None };
    if g.decision != decision {
        ctx.issues.error(file, ptr(p, "decision"), format!("{name} decides {} (04.111)", <&str>::from(decision)));
    }
    match (reads_fact, g.fact.is_some()) {
        (true, false) => ctx.issues.error(file, p.to_owned(), format!("{name} needs fact (04.114)")),
        (false, true) => ctx.issues.error(file, ptr(p, "fact"), format!("{name} reads no fact (04.114)")),
        _ => {}
    }
    let fact = g.fact.as_deref().and_then(|x| ctx.resolve(x, file, ptr(p, "fact")));
    Some(DeciderRef { decider: d, fact })
}

/// One sandbox entry: a literal value, or `{name}`, a sandbox value an extension finds.
fn sandbox_entry(s: &wp::SandboxEntry, p: String, f: &Found, ctx: &mut Ctx<'_>) -> Option<SandboxEntry> {
    let value = match s.value.as_str().and_then(|v| v.strip_prefix('{')).and_then(|v| v.strip_suffix('}')) {
        Some(name) => {
            SandboxValue::Found(ctx.code_ref::<kind::SandboxValue>(name, &f.owner, &f.file.file, ptr(&p, "value"))?)
        }
        None => SandboxValue::Literal(s.value.clone()),
    };
    Some(SandboxEntry { key: s.key.clone(), value, os: s.os })
}

/// Two sandbox entries setting one key from packs at the same depth of one level (resolutions 93, 175): which
/// one wins is not decided, unless both are lists (merged) or both set the same value. Entries of two levels go to two
/// settings files.
pub(super) fn check_sandbox_keys(
    policies: &BTreeMap<RuleId, Policy>,
    packs: &BTreeMap<PackId, Pack>,
    ctx: &mut Ctx<'_>,
) {
    let level = |p: &Policy| {
        p.provenance.owner.pack().and_then(|id| packs.get(id)).map_or(Level::Project, |pk| pk.activation.level())
    };
    let entries: Vec<(&RuleId, &Policy, &SandboxEntry)> = policies
        .iter()
        .filter_map(|(id, p)| match &p.body {
            PolicyBody::Controls { sandbox, .. } => Some(sandbox.iter().map(move |e| (id, p, e))),
            PolicyBody::Behaviour(_) => None,
        })
        .flatten()
        .collect();
    for (i, (id, p, e)) in entries.iter().enumerate() {
        for (other_id, other, o) in entries[..i].iter().filter(|(_, _, o)| o.key == e.key) {
            let same_os = e.os.is_none() || o.os.is_none() || e.os == o.os;
            let lists = matches!(
                (&e.value, &o.value),
                (SandboxValue::Literal(Value::Array(_)), SandboxValue::Literal(Value::Array(_)))
            );
            let differ = !lists && e.value != o.value;
            let same_place = level(p) == level(other) && p.provenance.owner.depth() == other.provenance.owner.depth();
            if same_os && differ && same_place {
                ctx.issues.error(
                    &p.provenance.file,
                    "/sandbox",
                    format!(
                        "{id} and {other_id} both set sandbox.{} from packs at the same depth (resolution 93)",
                        e.key
                    ),
                );
            }
        }
    }
}

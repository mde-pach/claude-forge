//! A policy file (spec 04): a behaviour, or permissions, guards and sandbox entries; and the sandbox keys policies
//! set together.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::hook::Saved;
use crate::ids::{FactName, RuleId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::{Builtin, kind};
use crate::model::condition::Site;
use crate::model::items::{Guard, Judges, Policy, SandboxEntry, SandboxValue, Via};
use crate::model::permission::{FileTool, RuleTool};
use crate::wire::policy as wp;

pub(super) fn policy(
    id: RuleId,
    f: &Found,
    (w, written): (wp::PolicyFile, Value),
    ctx: &mut Ctx<'_>,
) -> Option<Policy> {
    let file = &f.file.file;
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Policy);
    let controls = w.permissions.is_some() || w.guards.is_some() || w.sandbox.is_some();
    if w.behaviour.is_some() == controls {
        ctx.issues.error(
            file,
            "",
            "a policy holds permissions, guards or sandbox, or a behaviour alone (02 item shape)",
        );
        return None;
    }
    let judges = Judges {
        description: w.description,
        review: w.review,
        permissions: w.permissions.unwrap_or_default(),
        guards: w.guards.unwrap_or_default(),
        behaviour: w.behaviour,
    };
    check(&judges, file, ctx);
    let sandbox = w.sandbox.iter().flatten().enumerate();
    let sandbox = sandbox.filter_map(|(i, s)| sandbox_entry(s, ptr("/sandbox", i), f, ctx)).collect();
    let tests = w.tests.unwrap_or_default();
    if tests.matching.is_empty() && tests.not_matching.is_empty() && !judges.is_empty() {
        ctx.issues.error(file, "", "a policy has tests, unless it is made only of sandbox entries (04.125)");
    }
    Some(Policy {
        id,
        provenance: f.provenance(),
        judges: Saved::new(Judges::of_file(written), judges),
        when,
        sandbox,
        os_notes: w.os_notes.unwrap_or_default(),
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect(),
    })
}

/// What a policy judges calls by, checked against the names and deciders there are.
fn check(judges: &Judges, file: &FileRef, ctx: &mut Ctx<'_>) {
    if judges.review.is_some() && !judges.asks() {
        ctx.issues.error(file, "/review", "review is accepted only on a policy with an ask (04.92)");
    }
    if let Some(b) = &judges.behaviour {
        if b.kinds.is_empty() {
            let says = "a behaviour counts calls (count) or decides calls (decides) (resolution 94)";
            ctx.issues.error(file, "/behaviour", says);
        }
        for (at, files) in b.files() {
            if let Err(e) = crate::load::globs::loaded(files, &ctx.names.roles) {
                ctx.issues.error(file, ptr(&at, e.index), e.why);
            }
        }
    }
    for (i, p) in judges.permissions.iter().enumerate() {
        let at = ptr("/permissions", i);
        if let (Via::Hook, RuleTool::Named(tool)) = (p.via, p.rule.tool()) {
            let tools = <FileTool as strum::VariantNames>::VARIANTS.join(", ");
            let says = format!("a via: hook permission names a file tool ({tools}), not {tool} (04.95)");
            ctx.issues.error(file, ptr(&at, "rule"), says);
        }
        if p.via == Via::Settings && p.reason.is_some() {
            ctx.issues.error(file, ptr(&at, "reason"), "reason is given only via: hook (04.95)");
        }
    }
    for (i, g) in judges.guards.iter().enumerate() {
        guard(g, ptr("/guards", i), file, ctx);
    }
}

/// One guard: a command, a decider of its decision, or both; the decider given a fact when it reads one (04.111,
/// 04.114).
fn guard(g: &Guard, p: String, file: &FileRef, ctx: &mut Ctx<'_>) {
    if g.commands.as_ref().is_some_and(Vec::is_empty) {
        ctx.issues.error(file, ptr(&p, "command"), "no command is given: the guard would match none (04.110)");
    }
    let Some(name) = &g.decider else {
        if g.commands.is_none() {
            ctx.issues.error(file, p.clone(), "a guard gives command, decider or both");
        }
        if g.fact.is_some() {
            ctx.issues.error(file, ptr(&p, "fact"), "fact is what a decider reads: the guard names none (04.114)");
        }
        return;
    };
    let Some(Builtin::Decider { decision, reads_fact }) = ctx.builtin(name, false).map(|d| d.builtin()) else {
        ctx.issues.error(file, ptr(&p, "decider"), format!("no decider {name} (04.111)"));
        return;
    };
    if g.decision != decision {
        ctx.issues.error(file, ptr(&p, "decision"), format!("{name} decides {} (04.111)", <&str>::from(decision)));
    }
    match (reads_fact, &g.fact) {
        (true, None) => ctx.issues.error(file, p, format!("{name} needs fact (04.114)")),
        (false, Some(_)) => ctx.issues.error(file, ptr(&p, "fact"), format!("{name} reads no fact (04.114)")),
        (true, Some(fact)) => {
            ctx.resolve::<FactName>(fact.as_str(), file, ptr(&p, "fact"));
        }
        (false, None) => {}
    }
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

/// Two sandbox entries setting one key from packs at the same depth of one level (resolutions 93, 175): which one
/// wins is not decided, unless both are lists (merged) or both set the same value. A value found on the machine is
/// known when it is applied, and settled there. Entries of two levels go to two settings files.
pub(super) fn check_sandbox_keys(policies: &BTreeMap<RuleId, Policy>, ctx: &mut Ctx<'_>) {
    let entries: Vec<(&RuleId, &Policy, &SandboxEntry)> =
        policies.iter().flat_map(|(id, p)| p.sandbox.iter().map(move |e| (id, p, e))).collect();
    for (i, (id, p, e)) in entries.iter().enumerate() {
        for (other_id, other, o) in entries[..i].iter().filter(|(_, _, o)| o.key == e.key) {
            let same_os = e.os.is_none() || o.os.is_none() || e.os == o.os;
            let differ = match (&e.value, &o.value) {
                (SandboxValue::Literal(Value::Array(_)), SandboxValue::Literal(Value::Array(_))) => false,
                (SandboxValue::Literal(a), SandboxValue::Literal(b)) => a != b,
                _ => false,
            };
            let same_place = p.provenance.owner.depth() == other.provenance.owner.depth();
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

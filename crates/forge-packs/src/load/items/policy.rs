//! A policy file (spec 04): what it judges calls by and its sandbox entries; and the sandbox keys policies set
//! together.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::hook::Saved;
use crate::ids::{FactName, RuleId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::{Builtin, kind};
use crate::model::condition::Site;
use crate::model::guard::{Entry, Judges, Repeated, Run};
use crate::model::items::{Policy, SandboxEntry, SandboxValue};
use crate::model::permission::Decision;
use crate::wire::policy as wp;

pub(super) fn policy(
    id: RuleId,
    f: &Found,
    (w, written): (wp::PolicyFile, Value),
    ctx: &mut Ctx<'_>,
) -> Option<Policy> {
    let file = &f.file.file;
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Policy);
    let judges = w.judges;
    if judges.is_empty() && w.sandbox.is_none() {
        ctx.issues.error(file, "", "a policy holds deny, ask or sandbox (02 item shape)");
        return None;
    }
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
        note: w.note.unwrap_or_default(),
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect(),
    })
}

/// What a policy judges calls by, checked against the names and deciders there are.
fn check(judges: &Judges, file: &FileRef, ctx: &mut Ctx<'_>) {
    if judges.review.is_some() && !judges.asks() {
        ctx.issues.error(file, "/review", "review is accepted only on a policy with an ask (04.92)");
    }
    for (at, files) in judges.repeated.iter().flat_map(Repeated::placed_files) {
        if let Err(e) = crate::load::globs::loaded(files, &ctx.names.roles) {
            ctx.issues.error(file, ptr(at, e.index), e.why);
        }
    }
    for decision in [Decision::Deny, Decision::Ask] {
        for entry in judges.entries(decision) {
            match entry {
                Entry::Run(run) => decider(run, decision, file, ctx),
                Entry::Calls(calls) => {
                    for (at, role) in calls.roles.iter().filter(|(_, role)| !ctx.names.roles.contains(role)) {
                        ctx.issues.error(file, at, format!("no role {role} is loaded"));
                    }
                }
                Entry::Command(_) => {}
            }
        }
    }
}

/// An entry judged by the engine: a decider of that decision, given a fact when it reads one (04.111, 04.114).
fn decider(run: &Run, decision: Decision, file: &FileRef, ctx: &mut Ctx<'_>) {
    let (name, at) = (&run.decider, &run.at);
    let Some(Builtin::Decider { decision: decides, reads_fact }) = ctx.builtin(name, false).map(|d| d.builtin()) else {
        ctx.issues.error(file, ptr(at, "run"), format!("the engine has no decider forge/{name} (04.111)"));
        return;
    };
    if decision != decides {
        ctx.issues.error(file, ptr(at, "run"), format!("forge/{name} decides {} (04.111)", <&str>::from(decides)));
    }
    match (reads_fact, &run.fact) {
        (true, None) => ctx.issues.error(file, at, format!("forge/{name} needs `with: {{fact: …}}` (04.114)")),
        (false, Some(_)) => ctx.issues.error(file, ptr(at, "with"), format!("forge/{name} reads no fact (04.114)")),
        (true, Some(fact)) => {
            ctx.resolve::<FactName>(fact.as_str(), file, ptr(at, "with/fact"));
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

/// Two sandbox entries setting one key from packs at the same depth of one level: which one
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
                    format!("{id} and {other_id} both set sandbox.{} from packs at the same depth", e.key),
                );
            }
        }
    }
}

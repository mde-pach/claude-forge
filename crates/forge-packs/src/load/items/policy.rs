//! A policy file (spec 04): what it judges calls by and its sandbox entries; and the sandbox keys policies set
//! together.

use std::collections::BTreeMap;

use forge_core::keypath::Segments;
use serde_json::Value;

use crate::hook::Saved;
use crate::ids::{RuleId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::Builtin;
use crate::model::condition::Site;
use crate::model::guard::{Case, Judges, Run};
use crate::model::items::{Policy, SandboxEntry};
use crate::model::permission::Decision;
use crate::model::support::Tool;
use crate::wire::policy as wp;

pub(super) fn policy(
    id: RuleId,
    f: &Found,
    (w, written): (wp::PolicyFile, Value),
    tools: &BTreeMap<ToolId, Tool>,
    ctx: &mut Ctx<'_>,
) -> Option<Policy> {
    let file = &f.file.file;
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Policy);
    let judges = w.judges;
    if judges.is_empty() && w.sandbox.is_none() {
        ctx.issues.error(file, "", "a policy holds deny, ask or sandbox (02 item shape)");
        return None;
    }
    check(&judges, tools, file, ctx);
    let mut sandbox = Vec::new();
    for (key, value) in w.sandbox.into_iter().flatten() {
        match Segments::parse(&key) {
            Ok(key) => sandbox.push(SandboxEntry { key, value }),
            Err(why) => ctx.issues.error(file, ptr("/sandbox", &key), format!("{why} (04.116)")),
        }
    }
    let tests = w.tests.unwrap_or_default();
    if tests.matching.is_empty() && tests.not_matching.is_empty() && !judges.is_empty() {
        ctx.issues.error(file, "", "a policy has tests, unless it is made only of `sandbox` (04.125)");
    }
    Some(Policy {
        id,
        provenance: f.provenance(),
        judges: Saved::new(Judges::of_file(written), judges),
        when,
        sandbox,
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect(),
    })
}

/// What a policy judges calls by, checked against the names and Forge's own code there are.
fn check(judges: &Judges, tools: &BTreeMap<ToolId, Tool>, file: &FileRef, ctx: &mut Ctx<'_>) {
    if judges.review.is_some() && !judges.asks() {
        ctx.issues.error(file, "/review", "review is accepted only on a policy with an ask (04.92)");
    }
    for (at, role) in judges.roles().filter(|(_, role)| !ctx.names.roles.contains(role)).collect::<Vec<_>>() {
        ctx.issues.error(file, at, format!("no role {role} is loaded"));
    }
    // the hook is asked about the servers it knows (09.2)
    let known: Vec<&str> = tools.values().filter(|t| t.mcp.is_some()).map(|t| t.id.as_str()).collect();
    for (at, server) in judges.servers().filter(|(_, server)| !known.contains(&server.as_str())) {
        let known = known.join(", ");
        let why = format!(
            "no tool file describes an MCP server `{server}` (`mcp`): Forge knows {known}; a case on another one's tools \
             needs `via: settings` (04.95)"
        );
        ctx.issues.error(file, at, why);
    }
    for decision in [Decision::Deny, Decision::Ask] {
        for case in judges.cases(decision) {
            if let Case::Run(run) = case {
                decider(run, decision, file, ctx);
            }
        }
    }
}

/// A case Forge's own code judges: a decider of that decision (04.111).
fn decider(run: &Run, decision: Decision, file: &FileRef, ctx: &mut Ctx<'_>) {
    let (name, at) = (&run.decider, ptr(&run.at, "run"));
    let decides = ctx.builtin(name, false).map(|d| d.builtin());
    let Some(Builtin::Decider { decision: decides }) = decides else {
        ctx.issues.error(file, at, format!("the engine has no decider forge/{name} (04.111)"));
        return;
    };
    if decision != decides {
        ctx.issues.error(file, at, format!("forge/{name} decides {} (04.111)", <&str>::from(decides)));
    }
}

/// Two sandbox entries setting one key from packs at the same depth of one level: which one wins is not decided,
/// unless both are lists (merged) or both set the same value. Entries of two levels go to two settings files.
pub(super) fn check_sandbox_keys(policies: &BTreeMap<RuleId, Policy>, ctx: &mut Ctx<'_>) {
    let entries: Vec<(&RuleId, &Policy, &SandboxEntry)> =
        policies.iter().flat_map(|(id, p)| p.sandbox.iter().map(move |e| (id, p, e))).collect();
    for (i, (id, p, e)) in entries.iter().enumerate() {
        for (other_id, other, o) in entries[..i].iter().filter(|(_, _, o)| o.key == e.key) {
            let differ = !(e.value.is_array() && o.value.is_array()) && e.value != o.value;
            let same_place = p.provenance.owner.depth() == other.provenance.owner.depth();
            if differ && same_place {
                ctx.issues.error(
                    &p.provenance.file,
                    "/sandbox",
                    format!("{id} and {other_id} both set sandbox.{} from packs at the same depth", e.key),
                );
            }
        }
    }
}

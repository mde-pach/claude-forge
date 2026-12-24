//! The record's version keys and tables (spec 10 "The record").

use std::collections::BTreeMap;

use forge_core::hash::Sha256Hex;
use forge_core::ids::{RoleName, THIS_RELEASE};
use forge_model::{Audience as Binds, Plan, ProjectFacts};
use forge_packs::model::items::ScopeFiles;
use forge_packs::model::values::Polarity;
use forge_tools::ToolSpecs;

use super::CLAUDE_CODE_MIN;
use crate::artifact::Meta;

/// The record's version keys and tables (spec 10 "The record"): only what the repository says, so the shared record is
/// the same on every machine (10.53). The `rules` table holds every active rule, whoever it binds: a rule it lacks is
/// new (10.77). The other tables and the plan's fingerprint are of what binds everyone.
pub(super) fn meta(plan: &Plan<'_, '_>, tools: &ToolSpecs) -> Meta {
    let facts = plan.facts();
    let shared: Vec<_> = plan.rules().filter(|r| r.is_active() && r.binding.binds_project()).collect();
    // each with whether it binds everyone
    let active: BTreeMap<String, (String, bool)> = plan
        .rules()
        .filter(|r| r.is_active())
        .map(|r| (&r.rule.id, &r.rule.provenance, r.binding.binds_project()))
        .chain(
            plan.policies()
                .filter(|p| p.is_active())
                .map(|p| (&p.policy.id, &p.policy.provenance, p.binding.binds_project())),
        )
        .map(|(id, provenance, everyone)| (id.to_string(), (provenance.hash.to_string(), everyone)))
        .collect();
    let roles: BTreeMap<String, Vec<String>> = shared
        .iter()
        .filter_map(|r| match &r.rule.scope.files {
            ScopeFiles::Matching(patterns) => Some(patterns.roles()),
            _ => None,
        })
        .flatten()
        .map(|role| (role.to_string(), role_globs(facts, role)))
        .collect();
    let capabilities: BTreeMap<String, String> = plan
        .capabilities()
        .filter(|c| c.is_active() && c.binding.binds_project())
        .map(|c| (c.capability.offer.id.to_string(), c.capability.provenance.hash.to_string()))
        .collect();
    let tools: BTreeMap<String, String> = plan
        .tools_run(|binds| binds == Binds::Everyone)
        .iter()
        .filter_map(|t| tools.get(t))
        .filter_map(|s| s.provision.as_ref().map(|p| (s.id.to_string(), p.version.to_string())))
        .collect();
    let mut fp = String::new();
    for (id, at) in plan.activation().active() {
        fp.push_str(&format!("pack {id} {:?}\n", at.dirs(facts.units())));
    }
    for (id, (h, _)) in active.iter().filter(|(_, (_, everyone))| *everyone) {
        fp.push_str(&format!("rule {id} {h}\n"));
    }
    for (role, globs) in &roles {
        fp.push_str(&format!("role {role} {}\n", globs.join(" ")));
    }
    Meta {
        forge: THIS_RELEASE.clone(),
        claude_code_min: CLAUDE_CODE_MIN.to_string(),
        plan: Sha256Hex::of_bytes(fp.as_bytes()).to_string(),
        rules: active.into_iter().map(|(id, (h, _))| (id, h)).collect(),
        capabilities,
        roles,
        tools,
    }
}

/// A role's effective patterns as globs, an excluding one with a `!`.
fn role_globs(facts: &ProjectFacts<'_>, role: &RoleName) -> Vec<String> {
    let patterns = facts.roles().get(role).map(|eff| eff.patterns()).unwrap_or_default();
    patterns
        .iter()
        .map(|x| match x.pattern.polarity {
            Polarity::Include => x.pattern.glob.to_string(),
            Polarity::Exclude => format!("!{}", x.pattern.glob),
        })
        .collect()
}

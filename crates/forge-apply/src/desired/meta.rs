//! The record's version keys and tables (spec 10 "The record").

use std::collections::{BTreeMap, BTreeSet};

use forge_core::FORGE_VERSION;
use forge_core::hash::Sha256Hex;
use forge_core::ids::{ReleaseVersion, RoleName, ToolId};
use forge_model::{Audience as Binds, Plan, ProjectFacts};
use forge_packs::model::items::ScopeFiles;
use forge_packs::model::values::Polarity;
use forge_tools::ToolSpecs;

use super::CLAUDE_CODE_MIN;
use crate::record::Meta;

/// The record's version keys and tables (spec 10 "The record"): only what binds everyone, so the shared record is
/// the same on every machine (10.53).
pub(super) fn meta(plan: &Plan<'_, '_>, tools: &ToolSpecs) -> Meta {
    let facts = plan.facts();
    let shared: Vec<_> =
        plan.rules().filter(|r| r.placement.at().is_some() && r.binding.audience() == Binds::Everyone).collect();
    let mut rules: BTreeMap<String, String> =
        shared.iter().map(|r| (r.rule.id.to_string(), r.rule.provenance.hash.to_string())).collect();
    rules.extend(
        plan.policies()
            .filter(|p| p.is_active() && p.binding.audience() == Binds::Everyone)
            .map(|p| (p.policy.id.to_string(), p.policy.provenance.hash.to_string())),
    );
    let roles: BTreeMap<String, Vec<String>> = shared
        .iter()
        .filter_map(|r| match &r.rule.scope.files {
            ScopeFiles::Matching(patterns) => Some(patterns.roles()),
            _ => None,
        })
        .flatten()
        .map(|role| (role.to_string(), role_globs(facts, role)))
        .collect();
    let called: BTreeSet<&ToolId> = shared.iter().flat_map(|r| r.rule.enforce.iter().flat_map(|e| e.tools())).collect();
    let capabilities: BTreeMap<String, String> = plan
        .capabilities()
        .filter(|c| c.placement.at().is_some() && c.binding.audience() == Binds::Everyone)
        .map(|c| (c.capability.offer.id.to_string(), c.capability.provenance.hash.to_string()))
        .collect();
    let tools: BTreeMap<String, String> = called
        .into_iter()
        .filter_map(|t| tools.get(t))
        .filter_map(|s| s.provision.as_ref().map(|p| (s.id.to_string(), p.version.to_string())))
        .collect();
    let mut fp = String::new();
    for (id, at) in plan.activation().active() {
        fp.push_str(&format!("pack {id} {:?}\n", at.dirs(facts.units())));
    }
    for (id, h) in &rules {
        fp.push_str(&format!("rule {id} {h}\n"));
    }
    for (role, globs) in &roles {
        fp.push_str(&format!("role {role} {}\n", globs.join(" ")));
    }
    Meta {
        forge: ReleaseVersion::parse(FORGE_VERSION).expect("this build's version is exact"),
        claude_code_min: CLAUDE_CODE_MIN.to_string(),
        plan: Sha256Hex::of_bytes(fp.as_bytes()).to_string(),
        rules,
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

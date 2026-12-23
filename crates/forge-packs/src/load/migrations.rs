//! 05.107: a move to what Forge prefers. A tool's `preferred`, a range's `migration` (to the last range), the
//! `migration` of the releases before the first range, and a pack's `migrations` each become, in the pack that holds
//! them, a norm (where the project is on the old tool or release: what it uses, what Forge prefers, the command
//! that prints the guide) and an on-demand capability `<pack>/migrate-<name>` holding the guide and its sources.

use std::collections::BTreeMap;

use forge_core::version::{Version, VersionRange};

use crate::ids::{CapabilityId, PackId, ToolId};
use crate::issues::Issues;
use crate::model::Provenance;
use crate::model::condition::{Atom, Condition, DepOf, Node, Plan};
use crate::model::items::{Capability, Deliver, Migration, Norm, Offer, Pack};
use crate::model::support::{Guide, Tool};
use crate::model::values::Places;

/// One move, with where it was declared.
struct Move {
    pack: PackId,
    migration: Migration,
    provenance: Provenance,
}

/// The unit depends on one of `tool`'s packages, in `range` (any version without one).
fn uses(tool: &Tool, range: Option<&VersionRange>) -> Node {
    Node::Any(
        tool.packages
            .iter()
            .map(|(eco, name)| {
                Node::Atom(Atom::Dep {
                    of: DepOf::Ecosystem(eco.clone()),
                    names: vec![name.clone()],
                    range: range.cloned(),
                    places: Places::default(),
                })
            })
            .collect(),
    )
}

fn plan(node: Node) -> Condition<Plan> {
    // dependency atoms are plan-time (03.6)
    Condition::try_from_node(node).unwrap_or_else(|_| Condition::always())
}

/// The moves a tool file declares: to its `preferred` tool, and from its older releases to its last range.
fn of_tool(tool: &Tool, tools: &BTreeMap<ToolId, Tool>, issues: &mut Issues) -> Vec<Move> {
    let Some(pack) = tool.provenance.owner.pack().cloned() else { return Vec::new() };
    let mut out = Vec::new();
    let mut push = |name: String, from: String, to: String, when: Condition<Plan>, guide: &Guide| {
        // not gated by the tool's span (06.158): the move is for the releases outside it too
        let migration = Migration { name, from, to, when, tools: Vec::new(), guide: guide.clone() };
        out.push(Move { pack: pack.clone(), migration, provenance: tool.provenance.clone() });
    };
    let declares = tool.preferred.is_some()
        || tool.versions.as_ref().is_some_and(|v| {
            v.spans.iter().any(|s| s.migration.is_some()) || v.before.as_ref().is_some_and(|b| b.migration.is_some())
        });
    if declares && tool.packages.is_empty() {
        issues.error(
            &tool.provenance.file,
            "",
            "a tool with a migration declares `packages`: the project's dependency on it is what says it uses it (05.107)",
        );
        return Vec::new();
    }
    if let Some(p) = &tool.preferred {
        let to = tools.get(&p.tool);
        let when = match to.filter(|t| !t.packages.is_empty()) {
            Some(t) => Node::All(vec![uses(tool, None), Node::Not(Box::new(uses(t, None)))]),
            None => uses(tool, None),
        };
        let name = format!("{}-to-{}", tool.id, p.tool);
        push(name, tool.id.to_string(), p.tool.to_string(), plan(when), &p.guide);
    }
    let Some(versions) = &tool.versions else { return out };
    let Some(last) = versions.spans.last() else { return out };
    let target = format!("{} {}", tool.id, last.from);
    if let (Some(before), Some(first)) = (&versions.before, versions.spans.first())
        && let Some(guide) = &before.migration
    {
        let when = uses(tool, Some(&VersionRange::span(None, Some(&first.from))));
        let name = format!("{}-before-{}", tool.id, first.from.major());
        push(name, format!("{} before {}", tool.id, first.from), target.clone(), plan(when), guide);
    }
    // consecutive ranges with the same migration are one release line to move from (05.107): ranges split only
    // where their flags change keep one move
    let old = &versions.spans[..versions.spans.len() - 1];
    let mut i = 0;
    while i < old.len() {
        let first = &old[i];
        while i + 1 < old.len()
            && old[i + 1].migration == first.migration
            && old[i].to.as_ref() == Some(&old[i + 1].from)
        {
            i += 1;
        }
        let last = &old[i];
        i += 1;
        let (Some(guide), Some(to)) = (&first.migration, &last.to) else { continue };
        let when = uses(tool, Some(&VersionRange::span(Some(&first.from), Some(to))));
        let name = format!("{}-{}", tool.id, label(&first.from));
        push(name, format!("{} {} to before {to}", tool.id, first.from), target.clone(), plan(when), guide);
    }
    out
}

/// `4.0.2` → `4-0-2`: a name segment.
fn label(v: &Version) -> String {
    v.to_string().replace(['.', '+'], "-")
}

/// Every move becomes its pack's norm and capability; two moves of one name are refused.
pub(crate) fn desugar(
    packs: &mut BTreeMap<PackId, Pack>,
    tools: &BTreeMap<ToolId, Tool>,
    capabilities: &mut BTreeMap<CapabilityId, Capability>,
    issues: &mut Issues,
) {
    let mut moves: Vec<Move> = tools.values().flat_map(|t| of_tool(t, tools, issues)).collect();
    for pack in packs.values() {
        for m in &pack.migrations {
            moves.push(Move { pack: pack.id.clone(), migration: m.clone(), provenance: pack.provenance.clone() });
        }
    }
    let mut names: BTreeMap<String, PackId> = BTreeMap::new();
    for Move { pack: pack_id, migration: m, provenance } in moves {
        let name = format!("migrate-{}", m.name);
        if let Some(other) = names.insert(name.clone(), pack_id.clone()) {
            issues.error(&provenance.file, "", format!("the migration {name} is declared twice (here and in {other})"));
            continue;
        }
        let Ok(id) = CapabilityId::parse(&format!("{pack_id}/{name}")) else {
            issues.error(&provenance.file, "", format!("{name} is not a capability name"));
            continue;
        };
        let sources: Vec<String> = m.guide.sources.iter().map(|s| format!("- {s}")).collect();
        capabilities.insert(
            id.clone(),
            Capability {
                offer: Offer {
                    id,
                    description: format!("Moving the project from {} to {}, which Forge prefers.", m.from, m.to),
                    relevant: vec![format!("The task moves the project from {} to {}.", m.from, m.to)],
                    threshold: None,
                    deliver: Deliver::OnDemand,
                    text: format!(
                        "{} → {}\n\n{}\n\nFrom the official documentation:\n{}\n",
                        m.from,
                        m.to,
                        m.guide.guide.trim_end(),
                        sources.join("\n")
                    ),
                    yields_to: Vec::new(),
                },
                provenance,
                when: m.when.clone(),
                replaces: Vec::new(),
                moves: Some((m.from.to_string(), m.to.to_string())),
            },
        );
        if let Some(pack) = packs.get_mut(&pack_id) {
            pack.norms.push(Norm {
                text: format!(
                    "This project uses {}; Forge prefers {}. Keep to {} in this task; before a change that moves to {}, read `{}`.\n",
                    m.from,
                    m.to,
                    m.from,
                    m.to,
                    forge_core::use_command(&name)
                ),
                when: m.when,
                tools: m.tools,
            });
        }
    }
}

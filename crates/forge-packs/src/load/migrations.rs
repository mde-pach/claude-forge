//! 05.107: a move to what Forge prefers. A tool's `preferred`, each `releases.migration` (to the newest
//! release something changed at), and a pack's `migrations` each become, in the pack that holds
//! them, a norm (where the project is on the old tool or release: what it uses, what Forge prefers, the command
//! that prints the guide) and an on-demand capability `<pack>/migrate-<name>` holding the guide and its sources.

use std::collections::BTreeMap;

use forge_core::version::{Version, VersionRange};

use crate::ids::{CapabilityId, PackId, ToolId};
use crate::issues::Issues;
use crate::model::Provenance;
use crate::model::condition::{Atom, Condition, DepOf, DepOn, Node, Plan};
use crate::model::items::{Capability, Deliver, Migration, Norm, Offer, Pack};
use crate::model::package::{Package, PackageOf};
use crate::model::support::Tool;
use crate::model::tool_release::Guide;
use crate::model::values::Places;

/// One move, with where it was declared.
struct Move {
    pack: PackId,
    migration: Migration,
    provenance: Provenance,
}

/// The unit depends on `package`, in `range` (any version without one).
fn uses(package: &PackageOf, range: Option<&VersionRange>) -> Node {
    let PackageOf { ecosystem, name, .. } = package;
    let on = DepOn {
        of: DepOf::Ecosystem(ecosystem.clone()),
        package: Package { of: ecosystem.to_string(), name: name.clone(), range: range.cloned() },
    };
    Node::Atom(Atom::Dep { packages: vec![on], places: Places::default() })
}

fn plan(node: Node) -> Condition<Plan> {
    // dependency atoms are plan-time (03.6)
    Condition::of(node)
}

/// The moves a tool file declares: to its `preferred` tool, and from its older releases.
fn of_tool(tool: &Tool, tools: &BTreeMap<ToolId, Tool>, issues: &mut Issues) -> Vec<Move> {
    let Some(pack) = tool.provenance.owner.pack().cloned() else { return Vec::new() };
    let mut out = Vec::new();
    let mut push = |name: String, from: String, to: String, when: Condition<Plan>, guide: &Guide| {
        // not gated by the tool's span (06.158): the move is for the releases outside it too
        let migration = Migration { name, from, to, when, tools: Vec::new(), guide: guide.clone() };
        out.push(Move { pack: pack.clone(), migration, provenance: tool.provenance.clone() });
    };
    let declares = tool.preferred.is_some() || tool.releases.as_ref().is_some_and(|r| r.moves().next().is_some());
    if !declares {
        return Vec::new();
    }
    let Some(package) = &tool.package else {
        issues.error(
            &tool.provenance.file,
            "",
            "a tool with a migration says its `package`: the project's dependency on it is what says it uses it (05.107)",
        );
        return Vec::new();
    };
    if let Some(p) = &tool.preferred {
        let when = match tools.get(&p.tool).and_then(|t| t.package.as_ref()) {
            Some(to) => Node::All(vec![uses(package, None), Node::Not(Box::new(uses(to, None)))]),
            None => uses(package, None),
        };
        let name = format!("{}-to-{}", tool.id, p.tool);
        push(name, tool.id.to_string(), p.tool.to_string(), plan(when), &p.guide);
    }
    let Some(releases) = &tool.releases else { return out };
    let Some(newest) = releases.sources.keys().next_back() else { return out };
    for (from, to, guide) in releases.moves() {
        let when = plan(uses(package, Some(&VersionRange::span(from, Some(to)))));
        let (name, old) = match from {
            Some(from) => (label(from), format!("{} {from} to before {to}", tool.id)),
            None => (format!("before-{}", to.major()), format!("{} before {to}", tool.id)),
        };
        push(format!("{}-{name}", tool.id), old, format!("{} {newest}", tool.id), when, guide);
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
        let read = forge_core::use_command(id.as_str());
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
                    "This project uses {}; Forge prefers {}. Keep to {} in this task; before a change that moves to {}, read `{read}`.\n",
                    m.from,
                    m.to,
                    m.from,
                    m.to,
                ),
                when: m.when,
                tools: m.tools,
            });
        }
    }
}

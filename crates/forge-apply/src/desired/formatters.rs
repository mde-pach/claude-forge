//! The project's active formatters (10.13): a tool's formatting operation (`formats: true`, 06.148) that a rule
//! binding everyone calls, in effect, in a unit, with the rule's scope there. The caller resolves each tool in its unit and hands
//! forge-tools' [`forge_tools::format::Formatters`] the coverings; the diff formats through them.

use forge_core::ids::ToolId;
use forge_model::{Audience as Binds, Effect, Plan, ProjectFacts, ScopePath, UnitId, UnitScope};
use forge_packs::ids::OpName;
use forge_packs::model::items::{Action, Enforcement};
use forge_tools::ToolSpecs;
use forge_tools::format::format_op;

/// One active formatter in one unit.
pub struct ActiveFormatter<'p, 'c> {
    /// The tool.
    pub tool: ToolId,
    /// The unit it runs in.
    pub unit: UnitId,
    scope: &'p UnitScope<'c>,
    facts: &'p ProjectFacts<'c>,
}

impl ActiveFormatter<'_, '_> {
    /// Whether it covers a repository path: the rule calling it judges the path.
    pub fn covers(&self, path: &str) -> bool {
        self.scope.contains(self.facts, ScopePath::Repository(path))
    }
}

/// The tool operations an enforcement's `run` actions call. A `tool` enforcement (codes switched on) calls none.
fn called(e: &Enforcement) -> Vec<(&ToolId, &OpName)> {
    match e {
        Enforcement::Run(run) => std::iter::once(&run.whole)
            .chain(run.files.iter())
            .chain(run.format_stdin.iter())
            .filter_map(|a| match a {
                Action::Tool { tool, op, .. } => Some((tool, op)),
                Action::Shell { .. } | Action::Function { .. } | Action::Extension { .. } => None,
            })
            .collect(),
        Enforcement::Tool(_)
        | Enforcement::AstGrep(_)
        | Enforcement::Grep(_)
        | Enforcement::Keys(_)
        | Enforcement::Files(_) => Vec::new(),
    }
}

/// The plan's active formatters, in rule order: shared bytes are formatted only by what binds everyone.
pub fn formatters<'p, 'c>(plan: &'p Plan<'_, 'c>, specs: &ToolSpecs) -> Vec<ActiveFormatter<'p, 'c>> {
    let mut out = Vec::new();
    for r in plan.rules().filter(|r| r.binding.audience() == Binds::Everyone) {
        for u in &r.units {
            for e in u.enforcements.iter().filter(|e| !matches!(e.effect, Effect::NotInEffect(_))) {
                for (tool, op) in called(e.enforcement) {
                    if specs.get(tool).and_then(|s| format_op(s)) == Some(op) {
                        out.push(ActiveFormatter {
                            tool: tool.clone(),
                            unit: u.unit,
                            scope: &u.scope,
                            facts: plan.facts(),
                        });
                    }
                }
            }
        }
    }
    out
}

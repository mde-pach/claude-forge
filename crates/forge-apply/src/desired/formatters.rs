//! The project's active formatters (10.13): a tool's formatting operation (`formats: stdin`, 06.148) that an entry
//! (`format`) of a rule binding everyone has, in effect, in a unit, with the rule's scope there. The caller resolves each tool in its unit and hands
//! forge-tools' [`forge_tools::format::Formatters`] the coverings; the diff formats through them.

use forge_core::ids::ToolId;
use forge_model::{Plan, ProjectFacts, ScopePath, UnitId, UnitScope};
use forge_packs::model::support::Formats;

/// One active formatter in one unit.
pub struct ActiveFormatter<'p, 'c> {
    /// The tool.
    pub tool: ToolId,
    /// The unit it runs in.
    pub unit: UnitId,
    scope: UnitScope<'c>,
    facts: &'p ProjectFacts<'c>,
}

impl ActiveFormatter<'_, '_> {
    /// Whether it covers a repository path: the rule calling it judges the path.
    pub fn covers(&self, path: &str) -> bool {
        self.scope.contains(self.facts, ScopePath::Repository(path))
    }
}

/// The plan's active formatters, in rule order: shared bytes are formatted only by what binds everyone.
pub fn formatters<'p, 'c>(plan: &'p Plan<'_, 'c>) -> Vec<ActiveFormatter<'p, 'c>> {
    let (facts, catalog) = (plan.facts(), plan.facts().catalog());
    let mut out = Vec::new();
    for unit in plan.rules().filter(|r| r.binding.binds_project()).flat_map(|r| &r.units) {
        // one that reads no standard input formats no bytes
        let formats = |tool: &ToolId| catalog.tool(tool).is_some_and(|t| t.formats(Formats::Stdin).is_some());
        let formatters = unit.formatted(catalog).filter(|(tool, _)| formats(tool));
        out.extend(formatters.map(|(tool, scope)| ActiveFormatter {
            tool: tool.clone(),
            unit: unit.unit,
            scope,
            facts,
        }));
    }
    out
}

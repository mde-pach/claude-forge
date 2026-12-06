//! The project's active formatters (10.13): a tool declaring the `format` operation that a rule binding everyone
//! calls, in effect, in a unit, with the rule's scope there. The caller resolves each tool in its unit and hands
//! forge-tools' [`forge_tools::format::Formatters`] the coverings; the diff formats through them.

use forge_core::ids::ToolId;
use forge_model::{Audience as Binds, Effect, Plan, ProjectFacts, ScopePath, UnitId, UnitScope};
use forge_packs::model::items::{Action, Enforcement};
use forge_tools::ToolSpecs;
use forge_tools::format::{FORMAT_OP, formats};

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

/// The tools an enforcement calls as formatters: a `run` action calling the `format` operation. A `tool`
/// enforcement (codes switched on) makes no formatter.
fn called(e: &Enforcement) -> Vec<&ToolId> {
    match e {
        Enforcement::Run(run) => std::iter::once(&run.whole)
            .chain(run.files.iter())
            .chain(run.format_stdin.iter())
            .filter_map(|a| match a {
                Action::Tool { tool, op, .. } if op.as_str() == FORMAT_OP => Some(tool),
                Action::Tool { .. }
                | Action::Shell { .. }
                | Action::Function { .. }
                | Action::Extension { .. } => None,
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
pub fn formatters<'p, 'c>(
    plan: &'p Plan<'_, 'c>,
    specs: &ToolSpecs,
) -> Vec<ActiveFormatter<'p, 'c>> {
    let mut out = Vec::new();
    for r in plan
        .rules()
        .filter(|r| r.binding.audience() == Binds::Everyone)
    {
        for u in &r.units {
            for e in u
                .enforcements
                .iter()
                .filter(|e| !matches!(e.effect, Effect::NotInEffect(_)))
            {
                for tool in called(e.enforcement) {
                    if specs.get(tool).is_some_and(|s| formats(s)) {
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

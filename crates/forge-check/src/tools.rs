//! The tools a run's actions use: one port over forge-tools' resolver and the run's tool table, so executors bind
//! operations and resolve tools without knowing how the table is kept (06.11; the table is per process and never stored).

use std::path::Path;
use std::sync::Mutex;

use forge_core::ids::ToolId;
use forge_packs::model::support::Tool;
use forge_tools::runner::ToolRunner;
use forge_tools::{BoundOp, OpCall, Refusal, Resolution, ToolResolver, ToolSpecs, ToolTable, UnitView};

/// What a run asks of the tools.
pub trait Tools: Sync {
    /// Binds an operation call in the unit at `unit` (repository-relative).
    fn bind(&self, unit: &str, call: &OpCall) -> Result<BoundOp, Refusal>;

    /// Resolves `tool` in the unit at `unit`.
    fn resolve(&self, unit: &str, tool: &ToolId) -> Resolution;

    /// The runner every tool process goes through.
    fn runner(&self) -> ToolRunner<'_>;

    /// A tool's spec.
    fn spec(&self, tool: &ToolId) -> Option<&Tool>;

    /// Every tool's spec.
    fn specs(&self) -> &ToolSpecs;

    /// Whether `tool` is configured in the unit at `unit` (06.56): a `tool` enforcement is in effect only there,
    /// and a stand-in only where it is not (04.42, 04.47).
    fn configured(&self, unit: &str, tool: &ToolId) -> bool;

    /// Every unit's environment, each once (03.66).
    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord>;
}

/// The units of a repository as tool resolution sees them: the composition root builds them from the project
/// facts (forge-tools' [`UnitView`] port).
pub trait UnitViews: Sync {
    /// The unit at `dir` (repository-relative, `""`: the root).
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync);

    /// Every unit's environment, each once (03.66).
    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord>;
}

/// The port over a resolver and the run's tool table.
pub struct ToolBench<'w> {
    resolver: &'w ToolResolver<'w>,
    runner: ToolRunner<'w>,
    units: &'w dyn UnitViews,
    root: &'w Path,
    table: Mutex<ToolTable>,
}

impl std::fmt::Debug for ToolBench<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolBench").field("root", &self.root).finish_non_exhaustive()
    }
}

impl<'w> ToolBench<'w> {
    /// A bench over `resolver` (built under the run policy's download cell) and the repository's units, running
    /// tools through `runner` (the resolver's, or it asking no server).
    pub fn new(
        resolver: &'w ToolResolver<'w>,
        runner: ToolRunner<'w>,
        units: &'w dyn UnitViews,
        root: &'w Path,
    ) -> ToolBench<'w> {
        ToolBench { resolver, runner, units, root, table: Mutex::new(ToolTable::new()) }
    }

    fn table(&self) -> std::sync::MutexGuard<'_, ToolTable> {
        self.table.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Tools for ToolBench<'_> {
    fn bind(&self, unit: &str, call: &OpCall) -> Result<BoundOp, Refusal> {
        forge_tools::bind(&mut self.table(), self.resolver, self.units.unit(unit), call)
    }

    fn resolve(&self, unit: &str, tool: &ToolId) -> Resolution {
        self.table().resolve(self.resolver, self.units.unit(unit), tool).clone()
    }

    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord> {
        self.units.environments()
    }

    fn runner(&self) -> ToolRunner<'_> {
        self.runner
    }

    fn spec(&self, tool: &ToolId) -> Option<&Tool> {
        self.resolver.specs().get(tool).map(AsRef::as_ref)
    }

    fn specs(&self) -> &ToolSpecs {
        self.resolver.specs()
    }

    fn configured(&self, unit: &str, tool: &ToolId) -> bool {
        self.spec(tool).is_some_and(|s| forge_tools::config::configured(s, self.root, unit))
    }
}

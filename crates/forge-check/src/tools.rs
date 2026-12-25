//! The tools a run's actions use: one port over the Project's tool table, so executors bind operations and resolve
//! tools without knowing how the table is kept (06.11: one resolution per (tool, unit) per process, never stored).

use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::package::PackageOf;
use forge_packs::model::support::Tool;
use forge_tools::runner::ToolRunner;
use forge_tools::{BoundOp, OpCall, Refusal, Resolution, ToolSpecs, ToolTable, UnitView};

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

    /// Every unit's environment, each once (03.66).
    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord>;

    /// The version of the package `name` of `ecosystem` installed in the environment of the unit at `unit` (06.15).
    fn installed(&self, unit: &str, ecosystem: &Ecosystem, name: &str) -> Option<Version>;

    /// Those of the packages an enforcement `needs` (04.27) that the environment of the unit at `unit` does not hold.
    fn lacking<'n>(&self, unit: &str, needs: &'n [PackageOf]) -> Vec<&'n PackageOf>;

    /// The invocation's downloads: the trigger's run policy unless `FORGE_NO_DOWNLOAD` forbids them (06.96, 06.97).
    fn downloads(&self) -> crate::Downloads;
}

/// The units of a repository as tool resolution sees them: the composition root builds them from the project
/// facts (forge-tools' [`UnitView`] port).
pub trait UnitViews: Sync {
    /// The unit at `dir` (repository-relative, `""`: the root).
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync);

    /// Every unit's environment, each once (03.66).
    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord>;
}

/// The port over the Project's tool table and the repository's units.
pub struct ToolBench<'w> {
    table: &'w ToolTable<'w>,
    runner: ToolRunner<'w>,
    units: &'w dyn UnitViews,
}

impl std::fmt::Debug for ToolBench<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolBench").field("table", self.table).finish_non_exhaustive()
    }
}

impl<'w> ToolBench<'w> {
    /// A bench over `table` (under the downloads of the invocation's trigger) and the repository's units, running
    /// tools through `runner` (the table's, or it asking no server).
    pub fn new(table: &'w ToolTable<'w>, runner: ToolRunner<'w>, units: &'w dyn UnitViews) -> ToolBench<'w> {
        ToolBench { table, runner, units }
    }
}

impl Tools for ToolBench<'_> {
    fn bind(&self, unit: &str, call: &OpCall) -> Result<BoundOp, Refusal> {
        forge_tools::bind(self.table, self.units.unit(unit), call)
    }

    fn resolve(&self, unit: &str, tool: &ToolId) -> Resolution {
        self.table.resolve(self.units.unit(unit), tool)
    }

    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord> {
        self.units.environments()
    }

    fn runner(&self) -> ToolRunner<'_> {
        self.runner
    }

    fn installed(&self, unit: &str, ecosystem: &Ecosystem, name: &str) -> Option<Version> {
        forge_tools::unit::installed_version(self.units.unit(unit), ecosystem, name)
    }

    fn lacking<'n>(&self, unit: &str, needs: &'n [PackageOf]) -> Vec<&'n PackageOf> {
        needs.iter().filter(|n| self.units.unit(unit).lacks(n)).collect()
    }

    fn downloads(&self) -> crate::Downloads {
        self.table.downloads()
    }

    fn spec(&self, tool: &ToolId) -> Option<&Tool> {
        self.table.specs().get(tool).map(AsRef::as_ref)
    }

    fn specs(&self) -> &ToolSpecs {
        self.table.specs()
    }
}

//! The tools a run's actions use: the Project's tool table and the repository's units, so executors bind operations
//! and resolve tools without knowing how the table is kept (06.11: one resolution per (tool, unit) per process, never stored).

use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::version::Version;
use forge_packs::Catalog;
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::package::PackageOf;
use forge_tools::runner::ToolRunner;
use forge_tools::{BoundOp, OpCall, OpInputs, Refusal, Resolution, ToolTable, UnitView};

/// The units of a repository as tool resolution sees them: the composition root builds them from the project
/// facts (forge-tools' [`UnitView`] port).
pub trait UnitViews: Sync {
    /// The unit at `dir` (repository-relative, `""`: the root).
    fn unit(&self, dir: &str) -> &(dyn UnitView + Sync);

    /// Every unit's environment, each once (03.66).
    fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord>;
}

/// What a run asks of the tools, over the Project's tool table and the repository's units.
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

    /// Binds an operation call in the unit at `unit` (repository-relative).
    pub(crate) fn bind(&self, unit: &str, call: &OpCall) -> Result<BoundOp, Refusal> {
        forge_tools::bind(self.table, self.units.unit(unit), call)
    }

    /// The codes `call`'s operation lists, asked once of each release (06.167); `None` when it cannot run in the unit at
    /// `unit`, or could not say.
    pub(crate) fn codes(&self, (root, unit): (&Path, &str), call: &OpCall, inputs: &OpInputs) -> Option<Vec<String>> {
        let bound = self.bind(unit, call).ok()?;
        let key = format!("codes|{}|{}|{:?}", bound.resolved().tool, bound.op(), bound.version());
        if let Some(kept) = self.table.versions().answer(&key) {
            return Some(kept.lines().map(str::to_owned).collect());
        }
        let codes = forge_tools::read::codes(&bound, &bound.run(&self.runner, inputs).output().ok()?, root)?;
        self.table.versions().keep(&key, &codes.join("\n"));
        Some(codes)
    }

    /// Resolves `tool` in the unit at `unit`.
    pub fn resolve(&self, unit: &str, tool: &ToolId) -> Resolution {
        self.table.resolve(self.units.unit(unit), tool)
    }

    /// Every unit's environment, each once (03.66).
    pub(crate) fn environments(&self) -> Vec<forge_tools::unit::EnvironmentRecord> {
        self.units.environments()
    }

    /// The runner every tool process goes through.
    pub fn runner(&self) -> ToolRunner<'w> {
        self.runner
    }

    /// The version of the package `name` of `ecosystem` installed in the environment of the unit at `unit` (06.15).
    pub fn installed(&self, unit: &str, ecosystem: &Ecosystem, name: &str) -> Option<Version> {
        forge_tools::unit::installed_version(self.units.unit(unit), ecosystem, name)
    }

    /// Those of the packages an enforcement's types come from (`typed_by`, 04.27) that the environment of the unit at `unit` does not hold.
    pub(crate) fn lacking<'n>(&self, unit: &str, needs: &'n [PackageOf]) -> Vec<&'n PackageOf> {
        needs.iter().filter(|n| self.units.unit(unit).lacks(n)).collect()
    }

    /// The invocation's downloads: the trigger's run policy unless `FORGE_NO_DOWNLOAD` forbids them (06.96, 06.97).
    pub fn downloads(&self) -> crate::Downloads {
        self.table.downloads()
    }

    /// The catalog whose tools it resolves.
    pub fn catalog(&self) -> &'w Catalog {
        self.table.catalog()
    }
}

//! One pass over an opened level: its facts and plan, the tools of the plan, this machine's side of the desired
//! state, the change set and the open setups. Every setup command reads its level through [`analyse`].

use forge_apply::Actual;
use forge_apply::desired::formatters;
use forge_apply::setup::{Proposer, SetupProposal, propose, propose_again};
use forge_core::ids::SetupId;
use forge_project::ProjectServer;
use forge_tools::Resolutions;
use forge_tools::format::Formatters;

use crate::check::{Checker, checking};
use crate::context::Context;
use crate::exit::AppError;
use crate::pipeline::{Prepared, coverings, plan_tools, prepare};
use crate::project::{Opened, Target};

/// A level, read once.
pub(crate) struct Analysis<'a, 'c> {
    /// The level made ready: its plan, decisions and tools; it runs the setups' actions.
    pub(crate) level: &'a Checker<'a, 'c>,
    /// The level as opened.
    pub(crate) opened: &'a Opened<'c>,
    /// The plan's tools (its rules' and formatters'), resolved through the table.
    pub(crate) table: &'a Resolutions<'a>,
    /// The desired state, the record and the change set.
    pub(crate) prepared: Prepared,
    /// The MCP servers the project has (10.32).
    pub(crate) servers: Vec<ProjectServer<'c>>,
    /// The open setups.
    pub(crate) setups: Vec<SetupProposal>,
    /// What judging the setups noted.
    pub(crate) setup_notes: Vec<String>,
    /// What formats the files setups write.
    format: &'a Formatters<'a, 'a>,
}

impl Analysis<'_, '_> {
    /// `setup` proposed again on the files and the environments as they are now, after an accepted setup changed them
    /// (05.74).
    pub(crate) fn propose_again(&self, setup: &SetupId) -> Option<SetupProposal> {
        self.level.found_again(|level| {
            let judge = level.plan.judge_at_run(level.machine);
            let by = Proposer { plan: level.plan, judge: &judge, runner: level, format: self.format };
            propose_again(&by, setup, &Actual::new(self.opened.bases.clone()))
        })
    }
}

/// Reads `opened` (through [`checking`], the one way a level is read) and hands the analysis to `f`.
pub(crate) fn analyse<'s, R>(
    ctx: &Context<'_>,
    opened: &Opened<'s>,
    f: impl FnOnce(Analysis<'_, 's>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    checking(ctx, opened, |level| {
        let (plan, tools, units) = (level.plan, level.tools, level.units);
        let mut table = plan_tools(plan, tools, units);
        let actives = match opened.target {
            Target::Project(_) => formatters(plan),
            Target::User => Vec::new(),
        };
        let covering = coverings(plan, &actives, &mut table, units);
        let format = Formatters::new(tools.catalog(), tools.runner(), covering);
        let servers = level.mcp_servers()?;
        // 06.54: the release each tool resolves to at the root, so codes are written under the names it uses.
        let versions = table
            .iter()
            .filter(|(_, unit, _)| unit.is_empty())
            .filter_map(|(tool, _, r)| r.as_ref().ok().and_then(|t| Some((tool.clone(), t.version.clone()?))))
            .collect();
        let prepared = prepare(level, opened, (&servers, &versions), &format)?;
        let judge = plan.judge_at_run(level.machine);
        let by = Proposer { plan, judge: &judge, runner: level, format: &format };
        let (setups, setup_notes) = propose(&by, &Actual::new(opened.bases.clone()));
        f(Analysis { level, opened, table: &table, prepared, servers, setups, setup_notes, format: &format })
    })?
}

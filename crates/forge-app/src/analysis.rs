//! One pass over a loaded level: its facts and plan, the tools of the plan, this machine's side of the desired
//! state, the change set and the open setups. Every setup command reads its level through [`analyse`].

use std::sync::Mutex;

use forge_apply::Actual;
use forge_apply::desired::formatters;
use forge_apply::setup::{Proposer, SetupProposal, propose, propose_again};
use forge_core::ids::SetupId;
use forge_core::ids::ToolId;
use forge_model::Plan;
use forge_tools::format::Formatters;
use forge_tools::provision::NetPolicy;
use forge_tools::{ToolResolver, ToolTable};

use crate::check::checking;
use crate::context::Context;
use crate::exit::AppError;
use crate::pipeline::{AppSetupRunner, MachineSide, Prepared, coverings, prepare, tool_table};
use crate::project::{Loaded, Target};
use crate::wiring::{RegistrySandbox, ToolBase};

/// A level, read once.
pub(crate) struct Analysis<'a, 'f, 'c> {
    /// The command's context.
    pub(crate) ctx: &'a Context<'a>,
    /// The level as loaded.
    pub(crate) loaded: &'a Loaded<'a>,
    /// Its plan.
    pub(crate) plan: &'a Plan<'f, 'c>,
    /// The tool specs and the resolver's base.
    pub(crate) tools: &'a ToolBase<'a>,
    /// The resolver of this invocation.
    pub(crate) resolver: &'a ToolResolver<'a>,
    /// The plan's tools, resolved.
    pub(crate) table: &'a ToolTable,
    /// The desired state, the record and the change set.
    pub(crate) prepared: Prepared,
    /// The tools the project's MCP servers run on (06.99).
    pub(crate) server_pins: Vec<ToolId>,
    /// The open setups.
    pub(crate) setups: Vec<SetupProposal>,
    /// What judging the setups noted.
    pub(crate) setup_notes: Vec<String>,
    /// What runs the setups' actions.
    pub(crate) runner: &'a AppSetupRunner<'a, 'f, 'c>,
    /// What formats the files setups write.
    format: &'a Formatters<'a, 'a>,
    /// This machine, which judges run atoms (the setups', 05.67; the report's).
    pub(crate) machine: &'a crate::wiring::WithEnvironments<'a>,
}

impl Analysis<'_, '_, '_> {
    /// `setup` proposed again on the files as they are now, after an accepted setup changed them (05.74).
    pub(crate) fn propose_again(&self, setup: &SetupId) -> Option<SetupProposal> {
        let judge = self.plan.judge_at_run(self.machine);
        let by = Proposer { plan: self.plan, judge: &judge, runner: self.runner, format: self.format };
        propose_again(&by, setup, &Actual::new(self.loaded.bases.clone()))
    }
}

/// Reads `loaded` under the network policy `net` (through [`checking`], the one way a level is read) and hands the
/// analysis to `f`.
pub(crate) fn analyse<R>(
    ctx: &Context<'_>,
    loaded: &Loaded<'_>,
    net: NetPolicy,
    f: impl FnOnce(Analysis<'_, '_, '_>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    checking(ctx, loaded, net, |c| {
        let (world, plan, tools, resolver, units) = (ctx.world, c.plan, c.tools, c.resolver, c.units);
        let mut table = tool_table(plan, resolver, units);
        let actives = match loaded.target {
            Target::Project(_) => formatters(plan, &tools.specs),
            Target::User => Vec::new(),
        };
        let covering = coverings(plan, &actives, &mut table, resolver, units);
        let format = Formatters::new(&tools.specs, resolver.runner(), covering);
        let side = MachineSide::read(ctx, loaded, plan, c.servers().mcp_servers(&tools.specs))?;
        let server_pins = c.servers().mcp_pins();
        let sandbox = RegistrySandbox { registry: ctx.registry, catalog: &loaded.catalog, world };
        // 06.54: the release each tool resolves to at the root, so codes are written under the names it uses.
        let versions = table
            .iter()
            .filter(|(_, unit, _)| unit.is_empty())
            .filter_map(|(tool, _, r)| r.as_ref().ok().and_then(|t| Some((tool.clone(), t.version.clone()?))))
            .collect();
        let inputs = side.inputs(&tools.specs, loaded.target.settings(), &sandbox, &versions);
        let prepared = prepare(plan, loaded, &inputs, &format)?;
        let runner = AppSetupRunner {
            plan,
            loaded,
            resolver,
            units,
            world,
            registry: ctx.registry,
            table: Mutex::new(ToolTable::new()),
        };
        let judge = plan.judge_at_run(c.machine);
        let by = Proposer { plan, judge: &judge, runner: &runner, format: &format };
        let (setups, setup_notes) = propose(&by, &Actual::new(loaded.bases.clone()));
        f(Analysis {
            ctx,
            loaded,
            plan,
            tools,
            resolver,
            table: &table,
            prepared,
            server_pins,
            setups,
            setup_notes,
            runner: &runner,
            format: &format,
            machine: c.machine,
        })
    })?
}

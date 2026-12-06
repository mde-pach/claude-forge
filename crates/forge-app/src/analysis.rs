//! One pass over a loaded level: its facts and plan, the tools of the plan, this machine's side of the desired
//! state, the change set and the open setups. Every setup command reads its level through [`analyse`].

use std::sync::Mutex;

use forge_apply::Actual;
use forge_apply::desired::formatters;
use forge_apply::setup::{SetupProposal, propose};
use forge_model::Plan;
use forge_tools::format::Formatters;
use forge_tools::provision::NetPolicy;
use forge_tools::{ToolResolver, ToolTable};

use crate::context::Context;
use crate::exit::AppError;
use crate::pipeline::{AppSetupRunner, MachineSide, Prepared, coverings, prepare, tool_table};
use crate::project::{Loaded, Target};
use crate::servers::ProjectServers;
use crate::wiring::{FactsUnits, RegistrySandbox, ToolBase, machine};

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
    /// The open setups.
    pub(crate) setups: Vec<SetupProposal>,
    /// What judging the setups noted.
    pub(crate) setup_notes: Vec<String>,
    /// What runs the setups' actions.
    pub(crate) runner: &'a AppSetupRunner<'a, 'f, 'c>,
}

/// Reads `loaded` under the network policy `net` and hands the analysis to `f`.
pub(crate) fn analyse<R>(
    ctx: &Context<'_>,
    loaded: &Loaded<'_>,
    net: NetPolicy,
    f: impl FnOnce(Analysis<'_, '_, '_>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    let world = ctx.world;
    let facts = loaded.facts(world)?;
    let plan = loaded.plan(&facts)?;
    let tools = ToolBase::new(world, &loaded.catalog, loaded.repo.clone());
    let resolver = tools.resolver(net);
    let base = loaded.base().to_path_buf();
    let here = machine(world, &base);
    let units = FactsUnits::of(&plan, &base, &here);
    let mut table = tool_table(&plan, &resolver, &units);
    let actives = match loaded.target {
        Target::Project(_) => formatters(&plan, &tools.specs),
        Target::User => Vec::new(),
    };
    let covering = coverings(&plan, &actives, &mut table, &resolver, &units);
    let format = Formatters::new(&tools.specs, resolver.runner(), covering);
    let servers = ProjectServers {
        world,
        registry: ctx.registry,
        plan: &plan,
        root: &base,
        resolver: &resolver,
        units: &units,
        forge: ctx.exe,
    }
    .mcp_servers(&tools.specs);
    let side = MachineSide::read(ctx, loaded, &plan, servers)?;
    let sandbox = RegistrySandbox {
        registry: ctx.registry,
        catalog: &loaded.catalog,
        world,
    };
    // 06.54: the release each tool resolves to at the root, so codes are written under the names it uses.
    let versions = table
        .iter()
        .filter(|(_, unit, _)| unit.is_empty())
        .filter_map(|(tool, _, r)| r.as_ref().ok().map(|t| (tool.clone(), t.version.clone())))
        .collect();
    let inputs = side.inputs(&tools.specs, loaded.target.settings(), &sandbox, &versions);
    let prepared = prepare(&plan, loaded, &inputs, &format)?;
    let runner = AppSetupRunner {
        plan: &plan,
        loaded,
        resolver: &resolver,
        units: &units,
        world,
        registry: ctx.registry,
        table: Mutex::new(ToolTable::new()),
    };
    let (setups, setup_notes) = propose(
        &plan,
        &Actual::new(loaded.bases.clone()),
        &tools.specs,
        &runner,
        &format,
    );
    let ended = f(Analysis {
        ctx,
        loaded,
        plan: &plan,
        tools: &tools,
        resolver: &resolver,
        table: &table,
        prepared,
        setups,
        setup_notes,
        runner: &runner,
    });
    // 06.12: the versions read in this command are kept for the next.
    resolver.finish();
    ended
}

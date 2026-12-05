//! The runs the session asks for (after-edit, turn-end), composed over forge-check, and the tool table the
//! capability gates read. Tools resolve per process (R101).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_capabilities::{ToolHere, ToolsHere};
use forge_check::{
    AdviceLedger, ApprovedTests, Area, Check, EditPart, Edited, Engine, Request, RunResult,
    RunStatus, ToolBench,
};
use forge_core::ids::{RuleId, ToolId};
use forge_core::output::Severity;
use forge_core::platform::Platform;
use forge_core::world::home::RepoId;
use forge_model::ports::ThisMachine;
use forge_tools::provision::{NetPolicy, Offline, ProvisionPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::{ResolvePolicy, ResolverParts};
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::versions::{VersionCache, VersionCachePolicy};
use forge_tools::{ToolResolver, ToolSpec, ToolSpecs};

use super::planning::Planning;
use crate::error::HookError;
use crate::turn::{RunSummary, RunVerdict, TurnBase};

/// Whether a run may download tools (06.96): an after-edit run is on the hot path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Net {
    /// Only the tool cache.
    HotPath,
    /// As the run's policy allows.
    Allowed,
}

/// The tool resolver over this catalog, given to `f` while it lives.
pub(crate) fn with_resolver<R>(
    planning: &Planning<'_>,
    repo: &RepoId,
    net: Net,
    f: impl FnOnce(&ToolResolver<'_>, &ToolSpecs) -> Result<R, HookError>,
) -> Result<R, HookError> {
    let world = planning.world;
    let catalog = planning.catalog()?;
    let specs = ToolSpecs::from_tools(catalog.tools().filter(|t| ToolSpec::from_tool(t).is_ok()))
        .map_err(|e| HookError::Packs(format!("{e:?}")))?;
    let platform = Platform::current();
    let wants = match net {
        Net::HotPath => NetPolicy::CacheOnly(Offline::HotPath),
        Net::Allowed => NetPolicy::Allowed,
    };
    let provisioner = Provisioner::new(
        ProvisionWorld {
            home: &world.home,
            http: &world.http,
            proc: &world.proc,
            specs: &specs,
            platform,
            repo,
        },
        NetPolicy::decide(world.env.downloads(), wants),
        ProvisionPolicy::default(),
    );
    let search = SearchPath::new(
        provisioner.path_dirs(specs.iter().map(|s| s.id())),
        world.env.path_dirs(),
    );
    let versions = VersionCache::new(&world.home, VersionCachePolicy::default());
    let resolver = ToolResolver::new(
        ResolverParts {
            specs: &specs,
            provisioner,
            runner: ToolRunner::new(&world.proc, &search),
            versions: &versions,
            platform,
        },
        ResolvePolicy::default(),
    );
    let out = f(&resolver, &specs);
    resolver.finish();
    out
}

/// The capability gates' tool table: a tool resolves here without provisioning (05.17).
pub(crate) struct Here<'a> {
    pub(crate) resolver: &'a ToolResolver<'a>,
    pub(crate) specs: &'a ToolSpecs,
    pub(crate) root_unit: &'a (dyn forge_tools::UnitView + Sync),
}

impl ToolsHere for Here<'_> {
    fn tool(&self, tool: &ToolId) -> ToolHere {
        if self.specs.get(tool).is_none() {
            ToolHere::NotOfActivePack
        } else if self.resolver.resolve(self.root_unit, tool).is_ok() {
            ToolHere::Resolves
        } else {
            ToolHere::NotInstalled
        }
    }
}

/// What a run is asked.
pub(crate) enum Asked<'a> {
    /// After an edit of these repository files.
    AfterEdit(&'a [String]),
    /// At the end of the turn.
    TurnEnd,
}

/// The run's request and its turn base.
pub(crate) struct RunAsk<'a> {
    pub(crate) asked: Asked<'a>,
    pub(crate) base: Option<&'a TurnBase>,
    pub(crate) bases: &'a Path,
    pub(crate) advice: &'a AdviceLedger,
}

/// Runs a check of this project and reads its result as the session does.
pub(crate) fn run(planning: &Planning<'_>, ask: &RunAsk<'_>) -> Result<RunSummary, HookError> {
    let Some(project) = planning.scope.project.as_ref() else {
        return Err(HookError::NoPlan);
    };
    let world = planning.world;
    let engine = planning.engine;
    let catalog = planning.catalog()?;
    let (config, _) = planning.configs()?;
    let decisions = planning.decisions()?;
    let facts = planning.facts()?;
    let plan = planning.plan()?;
    let root = project.root.as_path();
    let net = match ask.asked {
        Asked::AfterEdit(_) => Net::HotPath,
        Asked::TurnEnd => Net::Allowed,
    };
    let turn = ask.base.map(|b| b.turn_start(ask.bases));
    let request = match ask.asked {
        Asked::AfterEdit(files) => Request::AfterEdit {
            area: Area::Repo,
            files: files
                .iter()
                .map(|f| Edited {
                    path: f.clone(),
                    previous: None,
                })
                .collect(),
            turn,
            part: EditPart::Immediate,
        },
        Asked::TurnEnd => Request::TurnEnd { turn },
    };
    with_resolver(planning, &project.repo, net, |resolver, _| {
        let views = engine.units.views(facts, root);
        let tools = ToolBench::new(resolver, views.as_ref(), root);
        let machine = ThisMachine::new(&world.env, root);
        let repo_state = world.home.repo_state_dir(&project.repo);
        let active: BTreeSet<RuleId> = plan
            .rules()
            .filter(|r| !r.units.is_empty())
            .map(|r| r.rule.id.clone())
            .collect();
        let approved = ApprovedTests::new();
        let functions = Engine::new(catalog, engine.ecosystems, &active, &approved);
        let check = Check {
            plan,
            decisions,
            settings: &config.settings,
            tools: &tools,
            registry: engine.registry,
            functions: &functions,
            code: engine.ecosystems,
            world,
            machine: &machine,
            git: &project.git,
            repo_state: &repo_state,
            only: None,
            ledger: ask.advice,
        };
        Ok(summary(&check.run(&request)?))
    })
}

/// A run result as the session reads it: errors first, each judged file's lines, the advice shown.
fn summary(r: &RunResult) -> RunSummary {
    let verdict = match r.status {
        RunStatus::Fail => RunVerdict::Fails,
        RunStatus::AdviceOnly => RunVerdict::Advises,
        RunStatus::Pass | RunStatus::NotRun => RunVerdict::Passes,
    };
    let mut findings: Vec<_> = r.output.findings.iter().collect();
    findings.sort_by_key(|f| f.severity);
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut advice = AdviceLedger::new();
    for f in &findings {
        if let Some(path) = f.paths().next() {
            by_file
                .entry(path.to_owned())
                .or_default()
                .push(f.agent_text());
        }
        if f.severity == Severity::Advice {
            advice.add(f);
        }
    }
    let text = findings
        .iter()
        .map(|f| f.agent_text())
        .collect::<Vec<_>>()
        .join("\n");
    RunSummary {
        verdict,
        text,
        by_file,
        advice,
        notes: r.output.notes.clone(),
    }
}

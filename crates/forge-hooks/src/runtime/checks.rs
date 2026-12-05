//! The runs the session asks for (after-edit, turn-end), composed over forge-check, and the tool table the
//! capability gates read. Tools resolve per process (R101).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_capabilities::{ToolHere, ToolsHere};
use forge_check::{
    AdviceLedger, Area, Check, EditPart, Edited, Engine, Request, RunResult, RunStatus, ToolBench,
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
use crate::decide::{Outside, OutsideArea, TurnView};
use crate::error::HookError;
use crate::store::Mirrored;
use crate::turn::{RunSummary, RunVerdict};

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

/// The capability gates' tool table (05.17, 05.18): a tool of a pack the plan has active in the unit the tool is
/// resolved in (the root), resolving there without provisioning.
pub(crate) struct Here<'a, 'p> {
    pub(crate) resolver: &'a ToolResolver<'a>,
    pub(crate) specs: &'a ToolSpecs,
    pub(crate) root_unit: &'a (dyn forge_tools::UnitView + Sync),
    pub(crate) catalog: &'p forge_packs::Catalog,
    pub(crate) plan: &'p forge_model::Plan<'p, 'p>,
}

impl Here<'_, '_> {
    /// Whether `tool` is a tool of a pack active in the root unit: a project-layer tool always is.
    fn of_active_pack(&self, tool: &ToolId) -> bool {
        self.catalog
            .tool(tool)
            .is_some_and(|t| match t.provenance.owner.pack() {
                None => true,
                Some(pack) => self
                    .plan
                    .activation()
                    .is_active(pack, forge_model::UnitId::ROOT),
            })
    }
}

impl ToolsHere for Here<'_, '_> {
    fn tool(&self, tool: &ToolId) -> ToolHere {
        if !self.of_active_pack(tool) {
            ToolHere::NotOfActivePack
        } else if self.specs.get(tool).is_some()
            && self.resolver.resolve(self.root_unit, tool).is_ok()
        {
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
    /// After an edit of a file outside the repository (09.60).
    Outside(&'a Outside<'a>),
    /// At the end of the turn.
    TurnEnd,
}

/// The run's request and what it reads of the turn.
pub(crate) struct RunAsk<'a> {
    pub(crate) asked: Asked<'a>,
    pub(crate) turn: TurnView<'a>,
    /// The session's `bases/` directory (the turn base's copies).
    pub(crate) bases: &'a Path,
    /// The session's `mirror/` directory (the outside mirror's copies).
    pub(crate) mirror: &'a Path,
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
        Asked::AfterEdit(_) | Asked::Outside(_) => Net::HotPath,
        Asked::TurnEnd => Net::Allowed,
    };
    let turn = ask.turn.base.map(|b| b.turn_start(ask.bases));
    let request = match ask.asked {
        Asked::Outside(file) => Request::AfterEdit {
            area: match file.area {
                OutsideArea::Scratch => Area::Scratch,
                OutsideArea::Elsewhere => Area::Outside,
            },
            files: vec![Edited {
                path: file.path.to_string_lossy().into_owned(),
                previous: match file.previous {
                    Some(Mirrored::Copied { copy }) => Some(ask.mirror.join(copy)),
                    Some(Mirrored::Absent | Mirrored::NotCopied) | None => None,
                },
            }],
            turn: None,
            part: EditPart::Immediate,
        },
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
        let functions = Engine::new(catalog, engine.ecosystems, &active, ask.turn.approved);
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
            ledger: ask.turn.advice,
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
    // A rule's hint is read once, after its last finding (04.18); a finding without a path is held under "".
    let last_of = |rule: &RuleId| findings.iter().rposition(|f| &f.rule == rule);
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut advice = AdviceLedger::new();
    let mut lines = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        let mut said = vec![f.agent_text()];
        if let Some((_, hint)) = r.hints.iter().find(|(rule, _)| rule == &f.rule)
            && last_of(&f.rule) == Some(i)
        {
            said.push(hint.clone());
        }
        by_file
            .entry(f.paths().next().unwrap_or_default().to_owned())
            .or_default()
            .extend(said.iter().cloned());
        lines.extend(said);
        if f.severity == Severity::Advice {
            advice.add(f);
        }
    }
    let text = lines.join("\n");
    RunSummary {
        verdict,
        text,
        by_file,
        advice,
        notes: r.output.notes.clone(),
    }
}

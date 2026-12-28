//! The pack host as a run sees it: the port through which every function of an action and every `prepare` is called
//! (ARCHITECTURE.md invariant 5; forge-project implements it), and what such a call holds of its unit ([`Held`]).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::ids::{RuleId, ToolId};
use forge_core::relpath;
use forge_model::{EcosystemCode, FactValue, Judge, Places as _, Plan, PlannedRule, UnitId};
use forge_packs::Catalog;
use forge_packs::ids::PackId;
use forge_packs::model::code::{CodeRef, kind};
use forge_sdk::Ports;
use forge_sdk::action::{ActionRequest, ActionResponse, AsBase, Coverage, NewDependency, RuleRef, Trigger};
use forge_sdk::ecosystem::{EnvVar, PrepareInput};
use serde_json::{Map, Value};

use crate::tools::ToolBench;

/// The pack host (forge-project): it looks the code up, builds its request, gives its ports, and answers for code that
/// breaks.
pub trait PackCode: EcosystemCode {
    /// Calls `function` for one action.
    fn check(&self, function: Function<'_>, call: &CheckCall<'_>) -> ActionResponse;

    /// Runs a `prepare` on a copy of the base tree (08.44): the variables runs in it set, or why it cannot be one.
    fn prepare(&self, code: &CodeRef<kind::Prepare>, input: &PrepareInput<'_>) -> Result<Vec<EnvVar>, String>;
}

/// What an action calls (04.72, 04.73).
#[derive(Clone, Copy)]
pub enum Function<'a> {
    /// A pack extension, given what its code entry declares.
    Extension(&'a CodeRef<kind::Check>),
    /// An engine function, given the tool its `with` names.
    Engine {
        /// Its name.
        name: &'a str,
        /// The tool.
        tool: Option<&'a ToolId>,
        /// The function.
        run: &'a dyn Fn(&ActionRequest, &Ports<'_>) -> ActionResponse,
    },
}

/// One call for an action (08 Formats, "Action request"), before what its code declares is added.
pub struct CheckCall<'a> {
    /// The packs.
    pub catalog: &'a Catalog,
    /// The run's tools.
    pub tools: &'a ToolBench<'a>,
    /// The tree the action runs in, absolute.
    pub root: &'a Path,
    /// The variables its tools' runs set there (a base tree copy's environments, 08.44).
    pub env: &'a [(String, OsString)],
    /// What it holds of its unit.
    pub held: &'a Held,
    /// The settings of every pack (07.35): an extension is given its own pack's.
    pub settings: &'a BTreeMap<PackId, Value>,
    /// The rule.
    pub rule: RuleRef,
    /// The run's trigger.
    pub trigger: Trigger,
    /// Its files, unit-relative.
    pub files: Vec<String>,
    /// What it judges, unit-relative.
    pub change: Coverage,
    /// Its run at the base in the working tree: the change's files as the base had them (08.71).
    pub as_base: Option<Vec<AsBase>>,
    /// The packages its changed manifests declare and their base copies did not.
    pub new_dependencies: Vec<NewDependency>,
    /// Its `with`.
    pub with: &'a Map<String, Value>,
    /// Its time left.
    pub timeout: Duration,
    /// Its own directory.
    pub tmp: PathBuf,
}

/// What pack code holds of a unit: read of the project facts and the plan on the planning thread, so calls run on any.
#[derive(Debug, Clone, Default)]
pub struct Held {
    /// The unit, repository-relative (`""`: the root).
    pub dir: String,
    /// The unit's known facts.
    pub facts: BTreeMap<String, String>,
    /// Roles, by name: their files in the unit, unit-relative, symbolic links left out (08.70).
    pub roles: BTreeMap<String, Vec<String>>,
    /// The unit's files, unit-relative, excluded ones and symbolic links left out (08.65, 08.70).
    pub listing: Vec<String>,
    /// The unit's declared dependencies: normalised name → version, by ecosystem.
    pub dependencies: BTreeMap<String, BTreeMap<String, String>>,
    /// The rules active in the unit whose `when` holds on this machine, sorted, whichever of them the run takes.
    pub active_rules: Vec<RuleId>,
    /// The packs active in the unit, sorted.
    pub active_packs: Vec<String>,
}

impl Held {
    /// The unit at `dir`, of which nothing more is read.
    pub(crate) fn at(dir: &str) -> Held {
        Held { dir: dir.to_owned(), ..Held::default() }
    }

    /// What `unit` has, without roles ([`Held::with_roles`]); `judge` decides the conditions left to the run
    /// ([`Plan::judge_at_run`]).
    pub fn of<'c>(plan: &Plan<'_, 'c>, unit: UnitId, judge: &Judge<'_, 'c>) -> Held {
        let facts = plan.facts();
        let u = facts.units().get(unit);
        let known = facts.facts_of(unit).into_iter().filter_map(|(name, v)| match v {
            FactValue::Known { value, .. } => Some((name.as_str().to_owned(), value)),
            FactValue::Unknown => None,
        });
        let judged = |f: &&String| u.path_of(f).is_some_and(|p| facts.is_judged(&p) && !facts.files().is_link(&p));
        let holds = |r: &&PlannedRule<'c>| {
            let here = r.units.iter().find(|ru| ru.unit == unit);
            here.is_some_and(|ru| ru.at_run(r.rule, judge).is_none_or(|v| v.holds()))
        };
        let mut active_rules: Vec<RuleId> = plan.rules().filter(holds).map(|r| r.rule.id.clone()).collect();
        active_rules.sort();
        Held {
            dir: u.dir().to_owned(),
            facts: known.collect(),
            roles: BTreeMap::new(),
            listing: u.files().iter().filter(judged).cloned().collect(),
            dependencies: dependencies(plan, unit),
            active_rules,
            active_packs: plan
                .activation()
                .active()
                .iter()
                .filter(|(_, at)| at.contains(unit))
                .map(|(id, _)| id.to_string())
                .collect(),
        }
    }

    /// With the files, in `unit`, of the roles named.
    #[must_use]
    pub fn with_roles(mut self, plan: &Plan<'_, '_>, unit: UnitId, names: &BTreeSet<String>) -> Held {
        let facts = plan.facts();
        let u = facts.units().get(unit);
        let own = |f: &&str| !u.path_of(f).is_some_and(|p| facts.files().is_link(&p));
        let named = facts.roles().all().filter(|r| names.contains(r.name().as_str()));
        self.roles = named
            .map(|r| {
                let files = facts.role_files_in(r.name(), unit).filter(own).map(str::to_owned).collect();
                (r.name().as_str().to_owned(), files)
            })
            .collect();
        self
    }

    /// A repository path as the unit's actions see it (08.25).
    pub(crate) fn relative(&self, path: &str) -> String {
        relpath::within(&self.dir, path).map_or_else(|| path.to_owned(), str::to_owned)
    }

    /// A unit-relative path as the repository's (08.25); one that names no repository path (absolute, or above the
    /// root) stays as printed (06.77).
    pub(crate) fn repo_path(&self, path: &str) -> String {
        relpath::join(&self.dir, path).unwrap_or_else(|| path.to_owned())
    }
}

/// The unit's declared dependencies: normalised name → version, by ecosystem.
pub(crate) fn dependencies(plan: &Plan<'_, '_>, unit: UnitId) -> BTreeMap<String, BTreeMap<String, String>> {
    let versions = |(eco, deps): (&forge_packs::ids::EcosystemId, &BTreeMap<String, forge_model::Dependency>)| {
        (eco.as_str().to_owned(), deps.iter().map(|(n, d)| (n.clone(), d.version.to_string())).collect())
    };
    plan.facts().deps(unit).all().map(versions).collect()
}

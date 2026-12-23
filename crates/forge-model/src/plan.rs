//! The compiled [`Plan`]: for one level and one repository, where every pack, rule, policy, norm, capability,
//! setup and tool switch-off applies, whom it binds, and — for rules — each unit's gate, scope and enforcements in
//! effect. Built once per command; forge-check, forge-guard, forge-apply, the hooks and the reports read it and
//! never re-derive it.

mod scope;

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::{AgentNames, ToolId};
use forge_core::version::VersionRange;
use forge_packs::ids::{CapabilityId, CatalogueId, Decidable, PackId, RoleName, RuleId, SetupId};
use forge_packs::model::condition::{Condition, Plan as PlanTime, Run, Time};
use forge_packs::model::items::{
    Action, Capability, Catalogue, Enforcement, Level, Norm, Pack, Phase, Policy, Rule, Setup, ToolOff,
};
use forge_packs::model::{Owner, Provenance};
pub use scope::{SavedScope, ScopePath, UnitScope};

use crate::activation::Activation;
use crate::decisions::Audience;
use crate::decisions::{Binding, Decisions};
use crate::eval::{Judge, Moment, PerUnit, PlanState, Truth, Verdict};
use crate::facts::ProjectFacts;
use crate::ports::{Machine, ToolConfigs};
use crate::units::{UnitId, Where};

/// How an item's own condition placed it.
#[derive(Debug, Clone)]
pub enum Held<'c> {
    /// It has no `when`: wherever its pack is.
    Unconditional,
    /// Its `when`, judged in each of its pack's units (and at the root).
    Condition(PerUnit<'c>),
}

/// Another item that takes this one's place in some units (02.20).
#[derive(Debug, Clone)]
pub struct Replacement {
    /// The replacing item.
    pub by: Decidable,
    /// Where it replaces this one: where the replacing item's pack is active.
    pub at: Where,
}

/// Why an item is active nowhere.
#[derive(Debug, Clone)]
pub enum Inactivity<'c> {
    /// Its pack is not active (02.27).
    PackInactive(PackId),
    /// Its `when` holds in none of its pack's units.
    Condition(PerUnit<'c>),
    /// Items replacing it cover every unit it would be active in (02.20).
    Replaced(Vec<Replacement>),
    /// A tool it is about is, in every unit it would hold in, at a version outside its tool file's span (06.158).
    OutsideSpan(SpanMiss<'c>),
}

/// Where an item applies.
#[derive(Debug, Clone)]
pub enum Placement<'c> {
    /// Active in these units.
    Active {
        /// Where, replacements taken out.
        at: Where,
        /// How its condition placed it.
        held: Held<'c>,
        /// Items that replace it in other units of its pack.
        replaced: Vec<Replacement>,
    },
    /// Active nowhere.
    Inactive(Inactivity<'c>),
}

impl<'c> Placement<'c> {
    /// Where it is active; `None` when it is not.
    pub fn at(&self) -> Option<&Where> {
        match self {
            Placement::Active { at, .. } => Some(at),
            Placement::Inactive(_) => None,
        }
    }

    /// Whether its own condition is not false in `unit` (it has none, or it holds or is unknown there), whatever
    /// holding at the root carries elsewhere (03.3).
    pub fn holds_in(&self, unit: UnitId) -> bool {
        self.verdict(unit).is_none_or(|v| v.truth != Truth::False)
    }

    /// The verdict of its condition in a unit, when it has a condition.
    fn verdict(&self, unit: UnitId) -> Option<&Verdict<'c>> {
        match self {
            Placement::Active { held: Held::Condition(per_unit), .. } => per_unit.of(unit),
            _ => None,
        }
    }
}

/// Whether a rule's `when` still has run atoms to judge in a unit (03.9, 03.10).
#[derive(Debug, Clone)]
pub enum Gate<'c> {
    /// It holds here: the rule runs.
    Holds,
    /// It is unknown at plan time: a run judges it on this machine ([`Plan::judge_at_run`]) before the rule runs;
    /// the verdict is the plan-time one, its deferred atoms the ones left.
    Deferred(Verdict<'c>),
}

/// A tool code a pack switches off where it is active (`tool_off`, 04.47).
#[derive(Debug, Clone, Copy)]
pub struct SwitchedOff<'c> {
    /// The code.
    pub code: &'c str,
    /// The pack switching it off.
    pub pack: &'c PackId,
    /// Why.
    pub reason: &'c str,
}

/// Why an enforcement of an active rule is not in effect in a unit (04.86), as far as the plan decides it. Whether
/// a tool is configured there is the tool table's answer, asked through [`crate::ToolConfigs`]; whether the
/// type service has an enforcement's `needs` is decided at run time. A rule that binds nobody here (07) has no unit
/// at all ([`PlannedRule::units`]).
#[derive(Debug, Clone)]
pub enum NotInEffect<'c> {
    /// Its tool is not configured in the unit (04.47, 06.20).
    NotConfigured {
        /// The tool.
        tool: &'c ToolId,
        /// Its codes no active pack switches off: those a config of the tool there would switch on.
        on: Vec<&'c str>,
    },
    /// It is a stand-in and the rule's `tool` enforcement of this tool is in effect here (04.42).
    StandIn(&'c ToolId),
    /// The roles its scope is made of hold no file here.
    EmptyRoles(Vec<&'c RoleName>),
    /// Every code of its `tool` enforcement is switched off by an active pack.
    CodesOff(Vec<SwitchedOff<'c>>),
    /// The pack whose code an action calls is not active here.
    ExtensionInactive(&'c PackId),
}

/// A unit's version of a tool, by its dependency on the tool's package, that the tool file's span does not cover
/// (06.158).
#[derive(Debug, Clone)]
pub struct SpanMiss<'c> {
    /// The tool, or the dependency a tool needs (`needed_by`).
    pub tool: &'c str,
    /// The unit's version of it, as its lock or declaration gives it (`5.0.0`, `<5.7.0`).
    pub version: String,
    /// The first version the tool file covers.
    pub from: &'c forge_core::version::Version,
    /// The first version past what it covers; `None`: every later one.
    pub to: Option<&'c forge_core::version::Version>,
    /// The tool that needs this one (a language) from `from` (`needs`); `None`: the span is the tool's own.
    pub needed_by: Option<&'c ToolId>,
    /// The codes a rule runs of the tool, all of them newer than the unit's version (06.52): `from` is the oldest
    /// release that has the first; empty: the span is the tool's.
    pub codes: Vec<&'c str>,
}

impl std::fmt::Display for SpanMiss<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (tool, version, from) = (self.tool, &self.version, self.from);
        if !self.codes.is_empty() {
            let codes = forge_core::text::shortened(&self.codes, 1, |n| format!("(and {n} more)")).join(" ");
            return write!(f, "the project's {tool} is {version}; {codes} needs {tool} {from} or later");
        }
        if let Some(by) = self.needed_by {
            return write!(f, "the project's {tool} is {version}; Forge's {by} needs {from} and later");
        }
        match self.to {
            None => write!(f, "the project's {tool} is {version}; Forge covers {from} and later"),
            Some(to) => write!(f, "the project's {tool} is {version}; Forge covers {from} to before {to}"),
        }
    }
}

/// An enforcement's state in one unit.
#[derive(Debug, Clone)]
pub enum Effect<'c> {
    /// In effect.
    InEffect,
    /// A `tool` enforcement with some codes switched off: the codes left on, and those off.
    SomeCodes {
        /// The codes in effect.
        on: Vec<&'c str>,
        /// The codes switched off.
        off: Vec<SwitchedOff<'c>>,
    },
    /// Not in effect.
    NotInEffect(NotInEffect<'c>),
}

/// One enforcement of a rule in one unit.
#[derive(Debug, Clone)]
pub struct EnforcementHere<'c> {
    /// The enforcement, as the catalog holds it.
    pub enforcement: &'c Enforcement,
    /// Its state here.
    pub effect: Effect<'c>,
}

impl<'c> EnforcementHere<'c> {
    /// Whether it is in effect here, wholly or with some codes.
    pub fn in_effect(&self) -> bool {
        !matches!(self.effect, Effect::NotInEffect(_))
    }

    /// A `tool` enforcement's codes switched on here; `None` when it is not one, or not in effect.
    pub fn codes_on(&self) -> Option<Vec<String>> {
        let t = self.enforcement.tool_check()?;
        match &self.effect {
            Effect::InEffect => Some(t.codes.clone()),
            Effect::SomeCodes { on, .. } => Some(on.iter().map(|c| (*c).to_owned()).collect()),
            Effect::NotInEffect(_) => None,
        }
    }
}

/// An active rule in one unit.
#[derive(Debug, Clone)]
pub struct RuleInUnit<'c> {
    /// The unit.
    pub unit: UnitId,
    /// Whether its `when` is left to judge at run time.
    pub gate: Gate<'c>,
    /// Its scope here.
    pub scope: UnitScope<'c>,
    /// Its enforcements here, in the rule's order.
    pub enforcements: Vec<EnforcementHere<'c>>,
}

impl<'c> RuleInUnit<'c> {
    /// The verdict of `rule`'s condition here when it is left to the run (03.10), as `judge` ([`Plan::judge_at_run`])
    /// decides it; `None` when nothing of it is left: it holds.
    pub fn at_run(&self, rule: &'c Rule, judge: &Judge<'_, 'c>) -> Option<Verdict<'c>> {
        match self.gate {
            Gate::Holds => None,
            Gate::Deferred(_) => Some(judge.eval(&rule.when, self.unit)),
        }
    }

    /// Whether it needs its unit's type service (06.126, 09.29): an enforcement in effect here that asks a code
    /// question (an `ast-grep` `where`), or a `typecheck` run of a language a type-service tool serves.
    pub fn asks_types(&self) -> bool {
        let served = self.scope.language().is_some_and(|l| l.types.is_some());
        self.enforcements.iter().any(|e| e.in_effect() && e.enforcement.asks_types(served))
    }

    /// The tools whose type service it needs here, by its enforcements in effect (06.126, 06.155).
    pub fn type_tools(&self, catalog: &'c forge_packs::Catalog) -> Vec<&'c ToolId> {
        let in_effect: Vec<_> = self.enforcements.iter().filter(|e| e.in_effect()).map(|e| e.enforcement).collect();
        forge_packs::model::items::type_tools(self.scope.language(), &in_effect, catalog)
    }
}

/// A rule in the plan.
#[derive(Debug, Clone)]
pub struct PlannedRule<'c> {
    /// The rule (severity, fix, hint, review, tests are its own).
    pub rule: &'c Rule,
    /// Whom it binds.
    pub binding: Binding,
    /// Where it is active.
    pub placement: Placement<'c>,
    /// Each unit where it is active and runs; empty when it is not active, or when it binds nobody here (decided
    /// `off`, or `personal` and not taken: 07.14–07.21, 04.86), so no run, hook or report needs to filter again.
    pub units: Vec<RuleInUnit<'c>>,
}

impl<'c> PlannedRule<'c> {
    /// Whether it is active somewhere (its placement holds in a unit), whomever it binds.
    pub fn is_active(&self) -> bool {
        self.placement.at().is_some()
    }

    /// The rule in the unit holding a repository path, if it is active there.
    pub fn at_path(&self, facts: &ProjectFacts<'c>, path: &str) -> Option<&RuleInUnit<'c>> {
        let unit = facts.units().of_path(path);
        self.units.iter().find(|u| u.unit == unit)
    }
}

/// A policy in the plan.
#[derive(Debug, Clone)]
pub struct PlannedPolicy<'c> {
    /// The policy.
    pub policy: &'c Policy,
    /// Whom it binds.
    pub binding: Binding,
    /// Where it is active.
    pub placement: Placement<'c>,
}

impl PlannedPolicy<'_> {
    /// Whether it is active somewhere (its placement holds in a unit), whomever it binds.
    pub fn is_active(&self) -> bool {
        self.placement.at().is_some()
    }
}

/// A norm in the plan.
#[derive(Debug, Clone)]
pub struct PlannedNorm<'c> {
    /// Its pack.
    pub pack: &'c Pack,
    /// Its index in the pack's `norms:`.
    pub index: usize,
    /// The norm.
    pub norm: &'c Norm,
    /// Where it holds (05.1, 05.2).
    pub placement: Placement<'c>,
}

/// A capability in the plan.
#[derive(Debug, Clone)]
pub struct PlannedCapability<'c> {
    /// The capability.
    pub capability: &'c Capability,
    /// Whom it binds (05.15).
    pub binding: Binding,
    /// Where it is active.
    pub placement: Placement<'c>,
}

impl PlannedCapability<'_> {
    /// Whether it is active somewhere (its placement holds in a unit), whomever it binds.
    pub fn is_active(&self) -> bool {
        self.placement.at().is_some()
    }
}

/// A catalogue in the plan.
#[derive(Debug, Clone)]
pub struct PlannedCatalogue<'c> {
    /// The catalogue.
    pub catalogue: &'c Catalogue,
    /// Whom it binds (05.94).
    pub binding: Binding,
    /// Where it is active.
    pub placement: Placement<'c>,
}

impl PlannedCatalogue<'_> {
    /// Whether it is active somewhere (its placement holds in a unit), whomever it binds.
    pub fn is_active(&self) -> bool {
        self.placement.at().is_some()
    }
}

/// A setup in the plan: where it may be open (05.67); whether an action has something to do is apply's to judge.
#[derive(Debug, Clone)]
pub struct PlannedSetup<'c> {
    /// The setup.
    pub setup: &'c Setup,
    /// Whether it is proposed (07.19).
    pub binding: Binding,
    /// Where its pack is active and its `when` holds.
    pub placement: Placement<'c>,
}

impl PlannedSetup<'_> {
    /// Whether it is active somewhere (its placement holds in a unit), whomever it binds.
    pub fn is_active(&self) -> bool {
        self.placement.at().is_some()
    }
}

/// A pack's `tool_off` entry, where its pack is active.
#[derive(Debug, Clone)]
pub struct PlannedToolOff<'c> {
    /// The pack.
    pub pack: &'c PackId,
    /// The entry.
    pub entry: &'c ToolOff,
    /// Where it holds.
    pub at: Where,
}

/// The compiled plan of one level.
#[derive(Debug)]
pub struct Plan<'f, 'c> {
    facts: &'f ProjectFacts<'c>,
    level: Level,
    activation: Activation<'c>,
    state: PlanState,
    rules: BTreeMap<RuleId, PlannedRule<'c>>,
    policies: BTreeMap<RuleId, PlannedPolicy<'c>>,
    norms: Vec<PlannedNorm<'c>>,
    capabilities: BTreeMap<CapabilityId, PlannedCapability<'c>>,
    catalogues: BTreeMap<CatalogueId, PlannedCatalogue<'c>>,
    setups: BTreeMap<SetupId, PlannedSetup<'c>>,
    tool_off: Vec<PlannedToolOff<'c>>,
}

impl<'f, 'c> Plan<'f, 'c> {
    /// Plans `level` over `facts` with `decisions`, asking `tools` where each tool is configured (04.47). Without
    /// the tool table (the user level: [`Decisions::none`] and [`ProjectFacts::user_level`]) pass
    /// [`EveryToolConfigured`](crate::EveryToolConfigured).
    pub fn build(
        facts: &'f ProjectFacts<'c>,
        decisions: &Decisions<'_>,
        level: Level,
        tools: &dyn ToolConfigs,
    ) -> Plan<'f, 'c> {
        let catalog = facts.catalog();
        let activation = Activation::compute(facts, decisions.project(), level);
        let configured = configured_tools(facts, tools);
        let mut state = PlanState { packs: activation.active().clone(), rules: BTreeMap::new(), configured };
        let placer = Placer { facts, activation: &activation, tools };

        // Rules and policies are one kind for `replaces` (02.22).
        let items: Vec<Item<'c>> = catalog
            .rules()
            .map(|r| Item::new(Decidable::Rule, &r.id, &r.provenance, When::Run(&r.when), &r.replaces))
            .chain(
                catalog
                    .policies()
                    .map(|p| Item::new(Decidable::Rule, &p.id, &p.provenance, When::Plan(&p.when), &p.replaces)),
            )
            .collect();
        let mut placed = placer.placements(decisions, &facts.judge(Moment::Plan, &state), &items).into_iter();
        let mut rules: BTreeMap<RuleId, PlannedRule<'c>> = BTreeMap::new();
        for (rule, (binding, mut placement)) in catalog.rules().zip(placed.by_ref()) {
            // 06.158: not where a tool it runs or is about is outside its span
            within_spans(facts, &mut placement, &rule.all_tools().collect::<Vec<_>>());
            within_codes(facts, &mut placement, rule);
            rules.insert(rule.id.clone(), PlannedRule { rule, binding, placement, units: Vec::new() });
        }
        let policies: BTreeMap<RuleId, PlannedPolicy<'c>> = catalog
            .policies()
            .zip(placed)
            .map(|(policy, (binding, placement))| (policy.id.clone(), PlannedPolicy { policy, binding, placement }))
            .collect();
        for r in rules.values_mut() {
            if r.binding.audience() != Audience::Nobody {
                r.units = placer.rule_units(r);
            }
        }
        leave_formatted(&mut rules);
        for r in rules.values() {
            if let Some(at) = r.placement.at()
                && r.binding.binds_project()
            {
                state.rules.insert(r.rule.id.clone(), at.clone());
            }
        }

        // Norms, capabilities and setups may name rules: they are judged with the rules placed.
        let judge = facts.judge(Moment::Plan, &state);
        let mut norms = Vec::new();
        let mut tool_off = Vec::new();
        for pack in catalog.packs() {
            for (index, norm) in pack.norms.iter().enumerate() {
                let mut placement = placer.place(&Owner::Pack(pack.id.clone()), &norm.when, &judge);
                // 06.158: not where a tool it is about is outside its span
                within_spans(facts, &mut placement, &norm.tools.iter().collect::<Vec<_>>());
                norms.push(PlannedNorm { pack, index, norm, placement });
            }
            if let Some(at) = activation.at(&pack.id) {
                tool_off.extend(pack.tool_off.iter().map(|entry| PlannedToolOff {
                    pack: &pack.id,
                    entry,
                    at: at.clone(),
                }));
            }
        }
        let items: Vec<Item<'c>> = catalog
            .capabilities()
            .map(|c| Item::new(Decidable::Capability, &c.offer.id, &c.provenance, When::Plan(&c.when), &c.replaces))
            .collect();
        let capabilities = catalog
            .capabilities()
            .zip(placer.placements(decisions, &judge, &items))
            .map(|(capability, (binding, placement))| {
                (capability.offer.id.clone(), PlannedCapability { capability, binding, placement })
            })
            .collect();
        let items: Vec<Item<'c>> = catalog
            .catalogues()
            .map(|c| Item::new(Decidable::Catalogue, &c.id, &c.provenance, When::Plan(&c.when), &c.replaces))
            .collect();
        let catalogues = catalog
            .catalogues()
            .zip(placer.placements(decisions, &judge, &items))
            .map(|(catalogue, (binding, placement))| {
                (catalogue.id.clone(), PlannedCatalogue { catalogue, binding, placement })
            })
            .collect();
        let items: Vec<Item<'c>> = catalog
            .setups()
            .map(|s| Item::new(Decidable::Setup, &s.id, &s.provenance, When::Run(&s.when), &s.replaces))
            .collect();
        let setups = catalog
            .setups()
            .zip(placer.placements(decisions, &judge, &items))
            .map(|(setup, (binding, mut placement))| {
                // 06.158: not where a tool it adds or runs is outside its span
                within_spans(facts, &mut placement, &setup.tools());
                (setup.id.clone(), PlannedSetup { setup, binding, placement })
            })
            .collect();
        drop(judge);

        Plan { facts, level, activation, state, rules, policies, norms, capabilities, catalogues, setups, tool_off }
    }

    /// The facts it was planned on.
    pub fn facts(&self) -> &'f ProjectFacts<'c> {
        self.facts
    }

    /// Its level.
    pub fn level(&self) -> Level {
        self.level
    }

    /// Where each pack is active, and why.
    pub fn activation(&self) -> &Activation<'c> {
        &self.activation
    }

    /// Every rule, by id, active or not.
    pub fn rules(&self) -> impl Iterator<Item = &PlannedRule<'c>> {
        self.rules.values()
    }

    /// The directories of the units where a rule `only` keeps asks the type service (06.126), sorted: what a check
    /// or a session loads. A unit with no file the rule judges asks it nothing.
    pub fn type_units(&self, only: impl Fn(&RuleId) -> bool) -> Vec<String> {
        let judges = |u: &&RuleInUnit<'c>| u.scope.first_file(self.facts).is_some();
        let mut out: Vec<String> = self
            .rules()
            .filter(|r| only(&r.rule.id))
            .flat_map(|r| r.units.iter())
            .filter(|u| !u.type_tools(self.facts.catalog()).is_empty())
            .filter(judges)
            .map(|u| self.facts.units().get(u.unit).dir().to_owned())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The rule `id`, if planned.
    pub fn rule(&self, id: &RuleId) -> Option<&PlannedRule<'c>> {
        self.rules.get(id)
    }

    /// Every policy, by id, active or not.
    pub fn policies(&self) -> impl Iterator<Item = &PlannedPolicy<'c>> {
        self.policies.values()
    }

    /// A policy.
    pub fn policy(&self, id: &RuleId) -> Option<&PlannedPolicy<'c>> {
        self.policies.get(id)
    }

    /// Every norm, by pack id then `norms:` order, holding or not.
    pub fn norms(&self) -> &[PlannedNorm<'c>] {
        &self.norms
    }

    /// The norms that hold, as the norms files give them (05.3–05.9): each with its trimmed text, an empty text left
    /// out and each text once, kept by the first active pack holding it (pack id order, then `norms:` order).
    pub fn holding_norms(&self) -> Vec<(&PlannedNorm<'c>, String)> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        self.norms
            .iter()
            .filter(|n| self.activation.at(&n.pack.id).is_some() && n.placement.at().is_some())
            .map(|n| (n, n.norm.text.trim().to_owned()))
            .filter(|(_, text)| !text.is_empty() && seen.insert(text.clone()))
            .collect()
    }

    /// Every capability, by id, active or not.
    pub fn capabilities(&self) -> impl Iterator<Item = &PlannedCapability<'c>> {
        self.capabilities.values()
    }

    /// The capabilities in effect (05.15): active somewhere and binding someone in this session (decided `off`, or
    /// `personal` and not taken, is not), in id order.
    pub fn capabilities_in_effect(&self) -> impl Iterator<Item = &'c Capability> + '_ {
        self.capabilities().filter(|p| p.is_active() && p.binding.audience() != Audience::Nobody).map(|p| p.capability)
    }

    /// The names the agent uses for what is in effect: the capabilities and the catalogues, together (05.57, 05.100).
    pub fn agent_names(&self) -> AgentNames {
        let capabilities = self.capabilities_in_effect().map(|c| c.offer.id.as_str());
        AgentNames::of(capabilities.chain(self.catalogues_in_effect().map(|c| c.id.as_str())))
    }

    /// A capability.
    pub fn capability(&self, id: &CapabilityId) -> Option<&PlannedCapability<'c>> {
        self.capabilities.get(id)
    }

    /// Every catalogue, by id, active or not.
    pub fn catalogues(&self) -> impl Iterator<Item = &PlannedCatalogue<'c>> {
        self.catalogues.values()
    }

    /// The catalogues in effect (05.94): active somewhere and binding someone in this session, in id order.
    pub fn catalogues_in_effect(&self) -> impl Iterator<Item = &'c Catalogue> + '_ {
        self.catalogues().filter(|p| p.is_active() && p.binding.audience() != Audience::Nobody).map(|p| p.catalogue)
    }

    /// The tools the project needs for the people `binds` holds for (06.99): those its rules in effect run (an active
    /// rule decided `off`, or `personal` and not taken, runs none).
    pub fn tools_run(&self, binds: impl Fn(Audience) -> bool) -> BTreeSet<ToolId> {
        let rules = self.rules().filter(|r| r.is_active() && binds(r.binding.audience()));
        rules.flat_map(|r| self.facts.catalog().tools_run(r.rule)).collect()
    }

    /// Every setup, by id, placed or not.
    pub fn setups(&self) -> impl Iterator<Item = &PlannedSetup<'c>> {
        self.setups.values()
    }

    /// The `tool_off` entries of active packs.
    pub fn tool_off(&self) -> &[PlannedToolOff<'c>] {
        &self.tool_off
    }

    /// What the `packs` and `rules` atoms read in this plan.
    pub fn state(&self) -> &PlanState {
        &self.state
    }

    /// A plan-time judge with this plan's state: for setup actions' `when` (05), `provision.expose.when` (06),
    /// and `forge explain`.
    pub fn judge(&self) -> Judge<'_, 'c> {
        self.facts.judge(Moment::Plan, &self.state)
    }

    /// A run-time judge on this machine: rules' deferred gates (03.10), enforcement, substitute and reader
    /// conditions, machine facts.
    pub fn judge_at_run<'a>(&'a self, machine: &'a dyn Machine) -> Judge<'a, 'c> {
        self.facts.judge(Moment::Run(machine), &self.state)
    }
}

/// One decidable item, as planning places it: its id, owner, condition and the items it replaces.
struct Item<'c> {
    id: Decidable,
    owner: &'c Owner,
    when: When<'c>,
    replaces: Vec<Decidable>,
}

/// An item's condition: rules, policies and setups are judged at run time, capabilities at plan time.
#[derive(Clone, Copy)]
enum When<'c> {
    Plan(&'c Condition<PlanTime>),
    Run(&'c Condition<Run>),
}

impl<'c> Item<'c> {
    fn new<I: Clone>(kind: fn(I) -> Decidable, id: &I, p: &'c Provenance, when: When<'c>, replaces: &[I]) -> Item<'c> {
        Item { id: kind(id.clone()), owner: &p.owner, when, replaces: replaces.iter().cloned().map(kind).collect() }
    }
}

/// Places items with the activation decided.
struct Placer<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    activation: &'a Activation<'c>,
    tools: &'a dyn ToolConfigs,
}

impl<'c> Placer<'_, 'c> {
    /// Where an owner's items may be: its pack's units, or every unit for the project layer (02.27).
    fn owner_at(&self, owner: &Owner) -> Result<Where, Inactivity<'c>> {
        match owner {
            Owner::Project => Ok(Where::Everywhere),
            Owner::Pack(p) => self.activation.at(p).cloned().ok_or_else(|| Inactivity::PackInactive(p.clone())),
        }
    }

    /// An item's placement: its owner's units where its condition is not false (03.9; holding at the root counts
    /// for every unit, 03.3).
    fn place<T: Time>(&self, owner: &Owner, when: &'c Condition<T>, judge: &Judge<'_, 'c>) -> Placement<'c> {
        let pack_at = match self.owner_at(owner) {
            Ok(at) => at,
            Err(why) => return Placement::Inactive(why),
        };
        if when.is_always() {
            return Placement::Active { at: pack_at, held: Held::Unconditional, replaced: Vec::new() };
        }
        let mut judged: std::collections::BTreeSet<UnitId> = pack_at.units(self.facts.units()).collect();
        judged.insert(UnitId::ROOT);
        let per_unit = judge.eval_units(when, &Where::Units(judged));
        match per_unit.not_false().and_then(|w| w.intersect(&pack_at)) {
            Some(at) => Placement::Active { at, held: Held::Condition(per_unit), replaced: Vec::new() },
            None => Placement::Inactive(Inactivity::Condition(per_unit)),
        }
    }

    /// Each item's binding and placement, in order, the replacements among them applied (02.20): an item is
    /// replaced where the replacing item's owner is active (every unit for a project item).
    fn placements(
        &self,
        decisions: &Decisions<'_>,
        judge: &Judge<'_, 'c>,
        items: &[Item<'c>],
    ) -> Vec<(Binding, Placement<'c>)> {
        let mut hits: BTreeMap<&Decidable, Vec<Replacement>> = BTreeMap::new();
        for item in items {
            let Ok(at) = self.owner_at(item.owner) else {
                continue;
            };
            for target in &item.replaces {
                hits.entry(target).or_default().push(Replacement { by: item.id.clone(), at: at.clone() });
            }
        }
        items
            .iter()
            .map(|item| {
                let mut placement = match item.when {
                    When::Plan(c) => self.place(item.owner, c, judge),
                    When::Run(c) => self.place(item.owner, c, judge),
                };
                self.replace(&mut placement, hits.get(&item.id));
                (decisions.binding(&item.id, item.owner), placement)
            })
            .collect()
    }

    fn replace(&self, placement: &mut Placement<'c>, hits: Option<&Vec<Replacement>>) {
        let Some(hits) = hits else { return };
        let Placement::Active { at, replaced, .. } = placement else {
            return;
        };
        let mut left = Some(at.clone());
        for r in hits {
            left = left.and_then(|w| w.minus(&r.at, self.facts.units()));
        }
        match left {
            Some(w) => {
                *at = w;
                replaced.extend(hits.iter().cloned());
            }
            None => *placement = Placement::Inactive(Inactivity::Replaced(hits.clone())),
        }
    }

    /// An active rule's units: gate, compiled scope and enforcements in effect, per unit.
    fn rule_units(&self, planned: &PlannedRule<'c>) -> Vec<RuleInUnit<'c>> {
        let Some(at) = planned.placement.at() else {
            return Vec::new();
        };
        let rule = planned.rule;
        let root_holds = planned.placement.verdict(UnitId::ROOT).is_some_and(|v| v.truth == Truth::True);
        let mut out = Vec::new();
        for unit in at.units(self.facts.units()) {
            let gate = match planned.placement.verdict(unit) {
                Some(v) if v.truth == Truth::Unknown && !root_holds => Gate::Deferred(v.clone()),
                _ => Gate::Holds,
            };
            let dir = self.facts.units().get(unit).dir().to_owned();
            let scope = UnitScope::compile(&rule.scope, unit, &dir, self.facts.catalog());
            let empty = scope::empty_roles(&rule.scope, unit, self.facts);
            let mut enforcements: Vec<EnforcementHere<'c>> = rule
                .enforce
                .iter()
                .map(|e| EnforcementHere { enforcement: e, effect: self.effect(e, &dir, unit, empty.as_ref()) })
                .collect();
            // 04.42: a stand-in applies only where none of the rule's `tool` enforcements is in effect.
            let tool_in_effect =
                enforcements.iter().filter(|h| h.in_effect()).find_map(|h| h.enforcement.tool_check()).map(|t| &t.tool);
            if let Some(tool) = tool_in_effect {
                for h in enforcements.iter_mut().filter(|h| h.enforcement.stand_in() && h.in_effect()) {
                    h.effect = Effect::NotInEffect(NotInEffect::StandIn(tool));
                }
            }
            out.push(RuleInUnit { unit, gate, scope, enforcements });
        }
        out
    }

    /// An enforcement's state in a unit (04.86, the plan's part).
    fn effect(&self, e: &'c Enforcement, dir: &str, unit: UnitId, empty: Option<&Vec<&'c RoleName>>) -> Effect<'c> {
        if let Some(roles) = empty {
            return Effect::NotInEffect(NotInEffect::EmptyRoles(roles.clone()));
        }
        if let Some(t) = e.tool_check() {
            let catalog = self.facts.catalog();
            let off: Vec<SwitchedOff<'c>> = catalog
                .packs()
                .filter(|p| self.activation.is_active(&p.id, unit))
                .flat_map(|p| p.tool_off.iter().map(move |o| (p, o)))
                .filter(|(_, o)| o.tool == t.tool && t.codes.contains(&o.code))
                .map(|(p, o)| SwitchedOff { code: &o.code, pack: &p.id, reason: &o.reason })
                .collect();
            let on: Vec<&'c str> =
                t.codes.iter().map(String::as_str).filter(|c| !off.iter().any(|o| o.code == *c)).collect();
            return match (on.is_empty(), off.is_empty()) {
                (true, false) => Effect::NotInEffect(NotInEffect::CodesOff(off)),
                _ if !self.tools.configured(&t.tool, dir) => {
                    Effect::NotInEffect(NotInEffect::NotConfigured { tool: &t.tool, on })
                }
                (_, true) => Effect::InEffect,
                (false, false) => Effect::SomeCodes { on, off },
            };
        }
        match e.actions().filter_map(Action::extension_pack).find(|p| !self.activation.is_active(p, unit)) {
            Some(pack) => Effect::NotInEffect(NotInEffect::ExtensionInactive(pack)),
            None => Effect::InEffect,
        }
    }
}

/// For each tool a `configured` atom of a norm or setup names, the units the project configures it for (06.56).
fn configured_tools<'c>(facts: &ProjectFacts<'c>, tools: &dyn ToolConfigs) -> BTreeMap<ToolId, BTreeSet<UnitId>> {
    let catalog = facts.catalog();
    let setups = catalog
        .setups()
        .flat_map(|s| std::iter::once(&s.when).chain(s.actions.iter().map(|a| &a.when)))
        .flat_map(|c| c.atoms());
    let norms = catalog.packs().flat_map(|p| p.norms.iter().flat_map(|n| n.when.atoms()));
    let named: BTreeSet<&ToolId> = setups
        .chain(norms)
        .filter_map(|a| match a {
            forge_packs::model::condition::Atom::Configured(tools) => Some(tools.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    let units = facts.units();
    named
        .into_iter()
        .map(|t| {
            let at = units.all().iter().filter(|u| tools.project_configures(t, u.dir())).map(|u| u.id()).collect();
            (t.clone(), at)
        })
        .collect()
}

/// 04.132: an `unformatted` rule's scope in a unit leaves out the files of each formatter rule (one with a `format`
/// run in effect there) active in that unit.
fn leave_formatted<'c>(rules: &mut BTreeMap<RuleId, PlannedRule<'c>>) {
    let formats = |ru: &RuleInUnit<'c>| {
        ru.enforcements
            .iter()
            .any(|h| h.in_effect() && matches!(h.enforcement, Enforcement::Run(r) if r.phase == Phase::Format))
    };
    let mut formatters: BTreeMap<UnitId, Vec<UnitScope<'c>>> = BTreeMap::new();
    for ru in rules.values().flat_map(|r| &r.units).filter(|ru| formats(ru)) {
        formatters.entry(ru.unit).or_default().push(ru.scope.clone());
    }
    for ru in rules.values_mut().filter(|r| r.rule.scope.unformatted).flat_map(|r| r.units.iter_mut()) {
        ru.scope.leave_formatted(formatters.get(&ru.unit).cloned().unwrap_or_default());
    }
}

/// `placement` without the units where one of `tools` is outside its span (06.158); inactive, with the first miss,
/// when none is left.
fn within_spans<'c>(facts: &ProjectFacts<'c>, placement: &mut Placement<'c>, tools: &[&'c ToolId]) {
    let Placement::Active { at, .. } = placement else { return };
    let missed: Vec<(UnitId, SpanMiss<'c>)> = at
        .units(facts.units())
        .filter_map(|u| tools.iter().find_map(|t| outside_span(facts, t, u)).map(|m| (u, m)))
        .collect();
    let Some((_, first)) = missed.first() else { return };
    let out = Where::Units(missed.iter().map(|(u, _)| *u).collect());
    match at.minus(&out, facts.units()) {
        Some(left) => *at = left,
        None => *placement = Placement::Inactive(Inactivity::OutsideSpan(first.clone())),
    }
}

/// The unit's version of `tool` when its tool file's span does not cover it (06.158): the version the unit's
/// dependency on the tool's package resolves to (03.25); none when the unit does not depend on it, or its version
/// cannot be read.
fn outside_span<'c>(facts: &ProjectFacts<'c>, tool: &'c ToolId, unit: UnitId) -> Option<SpanMiss<'c>> {
    let catalog = facts.catalog();
    let spec = catalog.tool(tool)?;
    // the tools it needs (a language) first: where it can be none from their floor on, it does not apply at all
    let needed = spec.needs.iter().find_map(|n| {
        let dep = dep_of(facts, unit, &n.ecosystem, &n.name)?;
        (!dep.may_be(&VersionRange::span(Some(&n.from), None))).then(|| SpanMiss {
            tool: &n.name,
            version: dep.shown(),
            from: &n.from,
            to: None,
            needed_by: Some(&spec.id),
            codes: Vec::new(),
        })
    });
    if needed.is_some() {
        return needed;
    }
    let spans = &spec.versions.as_ref()?.spans;
    let (first, last) = (spans.first()?, spans.last()?);
    let span = VersionRange::span(Some(&first.from), last.to.as_ref());
    let dep = tool_dep(facts, spec, unit)?;
    (!dep.may_be(&span)).then(|| SpanMiss {
        tool: tool.as_str(),
        version: dep.shown(),
        from: &first.from,
        to: last.to.as_ref(),
        needed_by: None,
        codes: Vec::new(),
    })
}

/// 06.52: a rule whose every enforcement is a tool's codes, all of them newer than a unit's version of the tool,
/// is not in that unit.
fn within_codes<'c>(
    facts: &ProjectFacts<'c>,
    placement: &mut Placement<'c>,
    rule: &'c forge_packs::model::items::Rule,
) {
    let Placement::Active { at, .. } = placement else { return };
    let checks: Vec<_> = rule.enforce.iter().map(|e| e.tool_check()).collect();
    if checks.is_empty() || checks.iter().any(Option::is_none) {
        return;
    }
    let catalog = facts.catalog();
    let miss = |unit: UnitId| -> Option<SpanMiss<'c>> {
        let mut found = None;
        for check in checks.iter().flatten() {
            let spec = catalog.tool(&check.tool)?;
            let dep = tool_dep(facts, spec, unit)?;
            let too_new: Vec<(&'c str, &'c forge_core::version::Version)> = check
                .codes
                .iter()
                .map(|c| {
                    let since = spec.codes.since.get(c)?;
                    (!dep.may_be(&VersionRange::span(Some(since), None))).then_some((c.as_str(), since))
                })
                .collect::<Option<_>>()?;
            let (_, from) = *too_new.first()?;
            found = Some(SpanMiss {
                tool: spec.id.as_str(),
                version: dep.shown(),
                from,
                to: None,
                needed_by: None,
                codes: too_new.iter().map(|(c, _)| *c).collect(),
            });
        }
        found
    };
    let missed: Vec<(UnitId, SpanMiss<'c>)> = at.units(facts.units()).filter_map(|u| miss(u).map(|m| (u, m))).collect();
    let Some((_, first)) = missed.first() else { return };
    let out = Where::Units(missed.iter().map(|(u, _)| *u).collect());
    match at.minus(&out, facts.units()) {
        Some(left) => *at = left,
        None => *placement = Placement::Inactive(Inactivity::OutsideSpan(first.clone())),
    }
}

/// The unit's dependency on one of `tool`'s packages; `None` when it has none.
fn tool_dep<'f>(
    facts: &'f ProjectFacts<'_>,
    tool: &forge_packs::model::support::Tool,
    unit: UnitId,
) -> Option<&'f crate::deps::Dependency> {
    tool.packages.iter().find_map(|(eco, name)| dep_of(facts, unit, eco, name))
}

/// A unit's dependency `name` of `ecosystem`; `None` without one.
fn dep_of<'f>(
    facts: &'f ProjectFacts<'_>,
    unit: UnitId,
    ecosystem: &forge_packs::ids::EcosystemId,
    name: &str,
) -> Option<&'f crate::deps::Dependency> {
    facts.deps(unit).of(ecosystem)?.get(&facts.normalise(ecosystem, name))
}

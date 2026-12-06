//! The compiled [`Plan`]: for one level and one repository, where every pack, rule, policy, norm, capability,
//! setup and tool switch-off applies, whom it binds, and — for rules — each unit's gate, scope and enforcements in
//! effect. Built once per command; forge-check, forge-guard, forge-apply, forge-hooks and the reports read it and
//! never re-derive it.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob};
use forge_core::ids::ToolId;
use forge_packs::ids::{CapabilityId, Decidable, PackId, RoleName, RuleId, SetupId};
use forge_packs::model::Owner;
use forge_packs::model::condition::{Condition, Time};
use forge_packs::model::ecosystem::Language;
use forge_packs::model::items::{
    Action, Capability, Enforcement, Level, Norm, Pack, Policy, Rule, Scope, ScopeFiles, Scratch,
    Setup, StandIn, ToolOff,
};
use forge_packs::model::values::{Anchor, FilePattern, Polarity};

use crate::activation::Activation;
use crate::decisions::Audience;
use crate::decisions::{Binding, Decisions};
use crate::eval::{Judge, Moment, PerUnit, PlanState, Truth, Verdict};
use crate::facts::ProjectFacts;
use crate::inputs::ConditionInputs;
use crate::ports::{EveryToolConfigured, Machine, ToolConfigs};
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

    /// The verdict of its condition in a unit, when it has a condition.
    fn verdict(&self, unit: UnitId) -> Option<&Verdict<'c>> {
        match self {
            Placement::Active {
                held: Held::Condition(per_unit),
                ..
            } => per_unit.of(unit),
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
/// a tool is configured there is the tool table's answer, asked through [`crate::ToolConfigs`] (R88); whether the
/// type service has an enforcement's `needs` is decided at run time. A rule that binds nobody here (07) has no unit
/// at all ([`PlannedRule::units`]).
#[derive(Debug, Clone)]
pub enum NotInEffect<'c> {
    /// Its tool is not configured in the unit (04.47, 06.20).
    NotConfigured(&'c ToolId),
    /// It is a stand-in and the rule's `tool` enforcement of this tool is in effect here (04.42).
    StandIn(&'c ToolId),
    /// The roles its scope is made of hold no file here.
    EmptyRoles(Vec<&'c RoleName>),
    /// Every code of its `tool` enforcement is switched off by an active pack.
    CodesOff(Vec<SwitchedOff<'c>>),
    /// The pack whose code an action calls is not active here.
    ExtensionInactive(&'c PackId),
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

/// A path a scope is asked about.
#[derive(Debug, Clone, Copy)]
pub enum ScopePath<'a> {
    /// A repository path.
    Repository(&'a str),
    /// An absolute path outside the repository (04.8).
    Outside(&'a str),
}

#[derive(Debug, Clone)]
enum ScopeEntry<'c> {
    Glob {
        polarity: Polarity,
        anchor: Anchor,
        written: &'c Glob,
        here: Option<Glob>,
    },
    Role {
        polarity: Polarity,
        role: &'c RoleName,
    },
}

/// A rule's scope in one unit (04.5–04.9), compiled: its globs anchored at the unit, its roles' files there.
#[derive(Debug, Clone)]
pub struct UnitScope<'c> {
    unit: UnitId,
    dir: String,
    language: Option<&'c Language>,
    entries: Option<Vec<ScopeEntry<'c>>>,
    scratch: Scratch,
}

impl<'c> UnitScope<'c> {
    fn compile(
        scope: &'c Scope,
        unit: UnitId,
        dir: &str,
        facts: &ProjectFacts<'c>,
    ) -> UnitScope<'c> {
        let language = scope
            .language
            .as_ref()
            .and_then(|l| facts.catalog().ecosystems().languages.get(l));
        let entries = match &scope.files {
            ScopeFiles::All => None,
            ScopeFiles::Matching(patterns) => Some(
                patterns
                    .entries()
                    .iter()
                    .map(|p| match p {
                        FilePattern::Glob {
                            polarity,
                            anchor,
                            glob,
                        } => {
                            let here = match anchor {
                                Anchor::Unit if !dir.is_empty() => {
                                    Glob::new(&format!("{dir}/{}", glob.as_str()), Dialect::SCOPE)
                                        .ok()
                                }
                                Anchor::Unit | Anchor::Repository => None,
                            };
                            ScopeEntry::Glob {
                                polarity: *polarity,
                                anchor: *anchor,
                                written: glob,
                                here,
                            }
                        }
                        FilePattern::Role { polarity, role } => ScopeEntry::Role {
                            polarity: *polarity,
                            role,
                        },
                    })
                    .collect(),
            ),
        };
        UnitScope {
            unit,
            dir: dir.to_owned(),
            language,
            entries,
            scratch: scope.scratch,
        }
    }

    /// The unit.
    pub fn unit(&self) -> UnitId {
        self.unit
    }

    /// The language whose files it judges, if it names one.
    pub fn language(&self) -> Option<&'c Language> {
        self.language
    }

    /// Whether scratch files are judged too (04.9).
    pub fn scratch(&self) -> Scratch {
        self.scratch
    }

    /// Whether the rule judges `path` in this unit (04.5–04.8). A repository path must be one of this unit's.
    pub fn contains(&self, facts: &ProjectFacts<'c>, path: ScopePath<'_>) -> bool {
        let (path, outside) = match path {
            ScopePath::Repository(p) => {
                if facts.units().of_path(p) != self.unit
                    || crate::files::RepoFiles::is_forges_own(p)
                {
                    return false;
                }
                (p, false)
            }
            ScopePath::Outside(p) => (p.trim_start_matches('/'), true),
        };
        let name = path.rsplit('/').next().unwrap_or(path);
        // R205: a language's globs say which names are its files; a hidden name (`.gitlab-ci.yml`) is judged as the
        // name without its dot. Reaching the file is the scope's job (03.15/03.16).
        let of_language = |l: &Language| {
            l.files.is_match(name)
                || name
                    .strip_prefix('.')
                    .is_some_and(|n| !n.is_empty() && l.files.is_match(n))
        };
        if self.language.is_some_and(|l| !of_language(l)) {
            return false;
        }
        let Some(entries) = &self.entries else {
            return true;
        };
        let hit = |polarity: Polarity| {
            entries.iter().any(|e| match e {
                ScopeEntry::Glob { polarity: p, .. } | ScopeEntry::Role { polarity: p, .. }
                    if *p != polarity =>
                {
                    false
                }
                ScopeEntry::Glob {
                    anchor: Anchor::Repository,
                    ..
                } if outside => false,
                ScopeEntry::Glob {
                    anchor: Anchor::Repository,
                    written,
                    ..
                } => written.is_match(path) && facts.files().reaches(written.as_str(), path),
                ScopeEntry::Glob { written, here, .. } => {
                    let glob = if outside {
                        *written
                    } else {
                        here.as_ref().unwrap_or(written)
                    };
                    glob.is_match(path) && (outside || facts.files().reaches(glob.as_str(), path))
                }
                ScopeEntry::Role { .. } if outside => false,
                ScopeEntry::Role { role, .. } => facts
                    .roles()
                    .get(role)
                    .is_some_and(|r| r.matches(facts.files(), facts.units(), path)),
            })
        };
        hit(Polarity::Include) && !hit(Polarity::Exclude)
    }

    /// Its patterns as repository globs (`!` before an exclusion), roles expanded to their effective patterns and
    /// unit globs anchored at the unit: what a tool given the scope as arguments reads.
    pub fn globs(&self, facts: &ProjectFacts<'c>) -> Vec<String> {
        let bang = |p: Polarity| if p == Polarity::Exclude { "!" } else { "" };
        let mut out = Vec::new();
        match &self.entries {
            None => out.push(if self.dir.is_empty() {
                "**".to_owned()
            } else {
                format!("{}/**", self.dir)
            }),
            Some(entries) => {
                for e in entries {
                    match e {
                        ScopeEntry::Glob {
                            polarity,
                            written,
                            here,
                            ..
                        } => {
                            out.push(format!(
                                "{}{}",
                                bang(*polarity),
                                here.as_ref().unwrap_or(written).as_str()
                            ));
                        }
                        ScopeEntry::Role { polarity, role } => {
                            for p in facts
                                .roles()
                                .get(role)
                                .into_iter()
                                .flat_map(|r| r.patterns())
                            {
                                let neg = (*polarity == Polarity::Exclude)
                                    != (p.polarity == Polarity::Exclude);
                                out.push(format!("{}{}", if neg { "!" } else { "" }, p.glob));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// The roles its include entries name when it is made of roles only and none holds a file here (04.7).
    fn empty_roles(&self, facts: &ProjectFacts<'c>) -> Option<Vec<&'c RoleName>> {
        let entries = self.entries.as_ref()?;
        let mut roles = Vec::new();
        for e in entries {
            match e {
                ScopeEntry::Glob {
                    polarity: Polarity::Include,
                    ..
                } => return None,
                ScopeEntry::Role {
                    polarity: Polarity::Include,
                    role,
                } => roles.push(*role),
                ScopeEntry::Glob { .. } | ScopeEntry::Role { .. } => {}
            }
        }
        let unit = facts.units().get(self.unit);
        let any_file = roles.iter().any(|name| {
            facts.roles().get(name).is_some_and(|r| {
                unit.files()
                    .iter()
                    .any(|f| r.matches(facts.files(), facts.units(), &unit.path_of(f)))
            })
        });
        (!roles.is_empty() && !any_file).then_some(roles)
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

impl RuleInUnit<'_> {
    /// Whether it needs its unit's type service (06.126, 09.29): an enforcement in effect here that asks a code
    /// question (an `ast-grep` `where`), or a `typecheck` run of a language a type-service tool serves.
    pub fn asks_types(&self) -> bool {
        let served = self.scope.language().is_some_and(|l| l.types.is_some());
        self.enforcements
            .iter()
            .filter(|e| !matches!(e.effect, Effect::NotInEffect(_)))
            .any(|e| match e.enforcement {
                Enforcement::AstGrep(a) => !a.where_.is_empty(),
                Enforcement::Run(r) => {
                    served && r.phase == forge_packs::model::items::Phase::Typecheck
                }
                Enforcement::Grep(_)
                | Enforcement::Tool(_)
                | Enforcement::Keys(_)
                | Enforcement::Files(_) => false,
            })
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
    setups: BTreeMap<SetupId, PlannedSetup<'c>>,
    tool_off: Vec<PlannedToolOff<'c>>,
    inputs: ConditionInputs,
}

impl<'f, 'c> Plan<'f, 'c> {
    /// Plans `level` over `facts` with `decisions`, every tool counting as configured (at user level:
    /// [`Decisions::none`] and [`ProjectFacts::user_level`]). A project plan that judges tool enforcements is built
    /// with [`Plan::build_with`].
    pub fn build(
        facts: &'f ProjectFacts<'c>,
        decisions: &Decisions<'_>,
        level: Level,
    ) -> Plan<'f, 'c> {
        Plan::build_with(facts, decisions, level, &EveryToolConfigured)
    }

    /// Plans `level` over `facts` with `decisions`, asking `tools` where each tool is configured (04.47, R88).
    pub fn build_with(
        facts: &'f ProjectFacts<'c>,
        decisions: &Decisions<'_>,
        level: Level,
        tools: &dyn ToolConfigs,
    ) -> Plan<'f, 'c> {
        let catalog = facts.catalog();
        let activation = Activation::compute(facts, decisions.project(), level);
        let mut state = PlanState {
            packs: activation.active().clone(),
            rules: BTreeMap::new(),
        };
        let placer = Placer {
            facts,
            activation: &activation,
            tools,
        };

        let mut rules: BTreeMap<RuleId, PlannedRule<'c>> = BTreeMap::new();
        let mut policies: BTreeMap<RuleId, PlannedPolicy<'c>> = BTreeMap::new();
        {
            let judge = facts.judge(Moment::Plan, &state);
            for rule in catalog.rules() {
                let binding =
                    decisions.binding(&Decidable::Rule(rule.id.clone()), &rule.provenance.owner);
                let placement = placer.place(&rule.provenance.owner, &rule.when, &judge);
                rules.insert(
                    rule.id.clone(),
                    PlannedRule {
                        rule,
                        binding,
                        placement,
                        units: Vec::new(),
                    },
                );
            }
            for policy in catalog.policies() {
                let binding = decisions.binding(
                    &Decidable::Rule(policy.id.clone()),
                    &policy.provenance.owner,
                );
                let placement = placer.place(&policy.provenance.owner, &policy.when, &judge);
                policies.insert(
                    policy.id.clone(),
                    PlannedPolicy {
                        policy,
                        binding,
                        placement,
                    },
                );
            }
        }
        // Rules and policies are one kind for `replaces` (02.22).
        let hits = placer.replacements(
            catalog
                .rules()
                .map(|r| {
                    (
                        Decidable::Rule(r.id.clone()),
                        &r.provenance.owner,
                        r.replaces
                            .iter()
                            .map(|x| Decidable::Rule(x.clone()))
                            .collect(),
                    )
                })
                .chain(catalog.policies().map(|p| {
                    (
                        Decidable::Rule(p.id.clone()),
                        &p.provenance.owner,
                        p.replaces
                            .iter()
                            .map(|x| Decidable::Rule(x.clone()))
                            .collect(),
                    )
                })),
        );
        for (id, r) in &mut rules {
            placer.replace(&mut r.placement, hits.get(&Decidable::Rule(id.clone())));
        }
        for (id, p) in &mut policies {
            placer.replace(&mut p.placement, hits.get(&Decidable::Rule(id.clone())));
        }
        for r in rules.values_mut() {
            if r.binding.audience() != Audience::Nobody {
                r.units = placer.rule_units(r);
            }
            if let Some(at) = r.placement.at()
                && r.binding.binds_project()
            {
                state.rules.insert(r.rule.id.clone(), at.clone());
            }
        }

        let mut norms = Vec::new();
        let mut capabilities = BTreeMap::new();
        let mut setups = BTreeMap::new();
        let mut tool_off = Vec::new();
        {
            let judge = facts.judge(Moment::Plan, &state);
            for pack in catalog.packs() {
                for (index, norm) in pack.norms.iter().enumerate() {
                    let placement = placer.place(&Owner::Pack(pack.id.clone()), &norm.when, &judge);
                    norms.push(PlannedNorm {
                        pack,
                        index,
                        norm,
                        placement,
                    });
                }
                if let Some(at) = activation.at(&pack.id) {
                    tool_off.extend(pack.tool_off.iter().map(|entry| PlannedToolOff {
                        pack: &pack.id,
                        entry,
                        at: at.clone(),
                    }));
                }
            }
            for capability in catalog.capabilities() {
                let binding = decisions.binding(
                    &Decidable::Capability(capability.id.clone()),
                    &capability.provenance.owner,
                );
                let placement =
                    placer.place(&capability.provenance.owner, &capability.when, &judge);
                capabilities.insert(
                    capability.id.clone(),
                    PlannedCapability {
                        capability,
                        binding,
                        placement,
                    },
                );
            }
            for setup in catalog.setups() {
                let binding =
                    decisions.binding(&Decidable::Setup(setup.id.clone()), &setup.provenance.owner);
                let placement = placer.place(&setup.provenance.owner, &setup.when, &judge);
                setups.insert(
                    setup.id.clone(),
                    PlannedSetup {
                        setup,
                        binding,
                        placement,
                    },
                );
            }
        }
        let hits = placer.replacements(catalog.capabilities().map(|c| {
            (
                Decidable::Capability(c.id.clone()),
                &c.provenance.owner,
                c.replaces
                    .iter()
                    .map(|x| Decidable::Capability(x.clone()))
                    .collect(),
            )
        }));
        for (id, c) in &mut capabilities {
            placer.replace(
                &mut c.placement,
                hits.get(&Decidable::Capability(id.clone())),
            );
        }
        let hits = placer.replacements(catalog.setups().map(|s| {
            (
                Decidable::Setup(s.id.clone()),
                &s.provenance.owner,
                s.replaces
                    .iter()
                    .map(|x| Decidable::Setup(x.clone()))
                    .collect(),
            )
        }));
        for (id, s) in &mut setups {
            placer.replace(&mut s.placement, hits.get(&Decidable::Setup(id.clone())));
        }

        Plan {
            facts,
            level,
            activation,
            state,
            rules,
            policies,
            norms,
            capabilities,
            setups,
            tool_off,
            inputs: ConditionInputs::of(catalog, facts.files()),
        }
    }

    /// The files the conditions of packs and items read, and those they matched (09.20): a session plan is rebuilt
    /// when they change.
    pub fn condition_inputs(&self) -> &ConditionInputs {
        &self.inputs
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

    /// A rule.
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

    /// Every capability, by id, active or not.
    pub fn capabilities(&self) -> impl Iterator<Item = &PlannedCapability<'c>> {
        self.capabilities.values()
    }

    /// A capability.
    pub fn capability(&self, id: &CapabilityId) -> Option<&PlannedCapability<'c>> {
        self.capabilities.get(id)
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
            Owner::Pack(p) => self
                .activation
                .at(p)
                .cloned()
                .ok_or_else(|| Inactivity::PackInactive(p.clone())),
        }
    }

    /// An item's placement: its owner's units where its condition is not false (03.9; holding at the root counts
    /// for every unit, 03.3).
    fn place<T: Time>(
        &self,
        owner: &Owner,
        when: &'c Condition<T>,
        judge: &Judge<'_, 'c>,
    ) -> Placement<'c> {
        let pack_at = match self.owner_at(owner) {
            Ok(at) => at,
            Err(why) => return Placement::Inactive(why),
        };
        if when.is_always() {
            return Placement::Active {
                at: pack_at,
                held: Held::Unconditional,
                replaced: Vec::new(),
            };
        }
        let mut judged: std::collections::BTreeSet<UnitId> =
            pack_at.units(self.facts.units()).collect();
        judged.insert(UnitId::ROOT);
        let per_unit = judge.eval_units(when, &Where::Units(judged));
        match per_unit.not_false().and_then(|w| w.intersect(&pack_at)) {
            Some(at) => Placement::Active {
                at,
                held: Held::Condition(per_unit),
                replaced: Vec::new(),
            },
            None => Placement::Inactive(Inactivity::Condition(per_unit)),
        }
    }

    /// For each replaced item, the items replacing it and where (02.20): where the replacing item's pack is active
    /// (every unit for a project item).
    fn replacements<'o>(
        &self,
        items: impl Iterator<Item = (Decidable, &'o Owner, Vec<Decidable>)>,
    ) -> BTreeMap<Decidable, Vec<Replacement>> {
        let mut out: BTreeMap<Decidable, Vec<Replacement>> = BTreeMap::new();
        for (by, owner, replaces) in items {
            let Ok(at) = self.owner_at(owner) else {
                continue;
            };
            for target in replaces {
                out.entry(target).or_default().push(Replacement {
                    by: by.clone(),
                    at: at.clone(),
                });
            }
        }
        out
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
        let root_holds = planned
            .placement
            .verdict(UnitId::ROOT)
            .is_some_and(|v| v.truth == Truth::True);
        let mut out = Vec::new();
        for unit in at.units(self.facts.units()) {
            let gate = match planned.placement.verdict(unit) {
                Some(v) if v.truth == Truth::Unknown && !root_holds => Gate::Deferred(v.clone()),
                _ => Gate::Holds,
            };
            let dir = self.facts.units().get(unit).dir().to_owned();
            let scope = UnitScope::compile(&rule.scope, unit, &dir, self.facts);
            let empty = scope.empty_roles(self.facts);
            let mut enforcements: Vec<EnforcementHere<'c>> = rule
                .enforce
                .iter()
                .map(|e| EnforcementHere {
                    enforcement: e,
                    effect: self.effect(e, &dir, unit, empty.as_ref()),
                })
                .collect();
            // 04.42: a stand-in applies only where none of the rule's `tool` enforcements is in effect.
            let tool_in_effect = enforcements.iter().find_map(|h| match h.enforcement {
                Enforcement::Tool(t) if !matches!(h.effect, Effect::NotInEffect(_)) => {
                    Some(&t.tool)
                }
                _ => None,
            });
            if let Some(tool) = tool_in_effect {
                for h in &mut enforcements {
                    let stand_in = match h.enforcement {
                        Enforcement::Grep(g) => g.stand_in,
                        Enforcement::AstGrep(a) => a.stand_in,
                        _ => continue,
                    };
                    if stand_in == StandIn::Allowed && !matches!(h.effect, Effect::NotInEffect(_)) {
                        h.effect = Effect::NotInEffect(NotInEffect::StandIn(tool));
                    }
                }
            }
            out.push(RuleInUnit {
                unit,
                gate,
                scope,
                enforcements,
            });
        }
        out
    }

    /// An enforcement's state in a unit (04.86, the plan's part).
    fn effect(
        &self,
        e: &'c Enforcement,
        dir: &str,
        unit: UnitId,
        empty: Option<&Vec<&'c RoleName>>,
    ) -> Effect<'c> {
        if let Some(roles) = empty {
            return Effect::NotInEffect(NotInEffect::EmptyRoles(roles.clone()));
        }
        match e {
            Enforcement::Tool(t) if !self.tools.configured(&t.tool, dir) => {
                Effect::NotInEffect(NotInEffect::NotConfigured(&t.tool))
            }
            Enforcement::Tool(t) => {
                let catalog = self.facts.catalog();
                let off: Vec<SwitchedOff<'c>> = catalog
                    .packs()
                    .filter(|p| self.activation.is_active(&p.id, unit))
                    .flat_map(|p| p.tool_off.iter().map(move |o| (p, o)))
                    .filter(|(_, o)| o.tool == t.tool && t.codes.contains(&o.code))
                    .map(|(p, o)| SwitchedOff {
                        code: &o.code,
                        pack: &p.id,
                        reason: &o.reason,
                    })
                    .collect();
                let on: Vec<&'c str> = t
                    .codes
                    .iter()
                    .map(String::as_str)
                    .filter(|c| !off.iter().any(|o| o.code == *c))
                    .collect();
                match (on.is_empty(), off.is_empty()) {
                    (_, true) => Effect::InEffect,
                    (true, false) => Effect::NotInEffect(NotInEffect::CodesOff(off)),
                    (false, false) => Effect::SomeCodes { on, off },
                }
            }
            Enforcement::Run(r) => {
                let actions = std::iter::once(&r.whole)
                    .chain(r.files.iter())
                    .chain(r.format_stdin.iter());
                let inactive = actions
                    .filter_map(|a| match a {
                        Action::Extension { code, .. } => Some(code.pack()),
                        Action::Tool { .. } | Action::Function { .. } | Action::Shell { .. } => {
                            None
                        }
                    })
                    .find(|p| !self.activation.is_active(p, unit));
                match inactive {
                    Some(pack) => Effect::NotInEffect(NotInEffect::ExtensionInactive(pack)),
                    None => Effect::InEffect,
                }
            }
            Enforcement::AstGrep(_)
            | Enforcement::Grep(_)
            | Enforcement::Keys(_)
            | Enforcement::Files(_) => Effect::InEffect,
        }
    }
}

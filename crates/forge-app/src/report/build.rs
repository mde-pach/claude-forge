//! Building the [`Report`] once from the plan, the decisions, the record, the change set and this machine
//! (11.17). Nothing here decides anything: every value is read from the concept that owns it.

use std::collections::BTreeSet;

use forge_apply::record::Recorded;
use forge_apply::setup::SetupProposal;
use forge_apply::{Audience as ApplyAudience, ChangeSet, Edit, Ownership, Record};
use forge_capabilities::{
    Availability, Capabilities, CapabilityLog, OffReason, SelectorConfig, SelectorState,
    SelectorStore,
};
use forge_core::FORGE_VERSION;
use forge_core::output::Note;
use forge_core::world::env::Switch;
use forge_model::{
    Audience, Binding, Cause, Effect, Inactive, Inactivity, NotInEffect, PackState, PatternSource,
    PersonSays, Placement, Plan, ProjectSays, Reason, Truth, Verdict,
};
use forge_packs::Origin;
use forge_packs::ids::Decidable;
use forge_packs::model::Provenance;
use forge_packs::model::condition::Atom;
use forge_packs::model::items::{Deliver, Enforcement, Level};
use forge_packs::model::values::Polarity;
use forge_services::policy::{SUPERVISION, WAITS};
use forge_services::server::{Place, ServerName};
use forge_services::start::Starter;
use forge_tools::{ToolSpecs, ToolTable, Unavailable};

use super::unified::unified;
use super::{
    AuditLine, CapabilitiesSection, CapabilityLine, ChangeLine, CommitCheck, Counts,
    EnforcementLine, ForgeLine, MissingTool, PackLine, PersonalLine, PinLine, ReplacedTool, Report,
    RoleLine, RolePatternLine, RuleLine, ServerLine, SetupsSection, ToolsSection, WhyLine,
};
use crate::context::Context;
use crate::pipeline::{Prepared, TableHere, enforcement_tools};
use crate::project::Loaded;
use crate::wiring::machine;

/// What a report is read from.
pub(crate) struct Sources<'a, 'f, 'c> {
    pub(crate) ctx: &'a Context<'a>,
    pub(crate) loaded: &'a Loaded<'a>,
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) prepared: &'a Prepared,
    pub(crate) table: &'a ToolTable,
    pub(crate) specs: &'a ToolSpecs,
    pub(crate) setups: &'a [SetupProposal],
    pub(crate) notes: Vec<Note>,
    /// The audits run for this report (06.104).
    pub(crate) audits: &'a crate::audit::Audits,
}

/// A verdict's deciding atoms, in one line (03.11): `<atom>: <what was seen>; …`.
pub(crate) fn because(v: &Verdict<'_>) -> String {
    let parts: Vec<String> = v
        .deciding()
        .iter()
        .filter_map(|d| match &d.reason {
            Reason::Atom { atom, seen, .. } => Some(format!("{}: {seen}", atom_text(atom))),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        "its condition".to_owned()
    } else {
        parts.join("; ")
    }
}

/// An atom with its argument, as written in a condition (03.11): `files [never.flag]`, `env ACME_X`.
/// Every atom of a verdict's tree with what it saw.
fn seen_atoms(v: &Verdict<'_>, out: &mut Vec<(*const Atom, String)>) {
    match &v.reason {
        Reason::Atom { atom, seen, .. } => out.push((std::ptr::from_ref(*atom), seen.to_string())),
        Reason::Not(child) => seen_atoms(child, out),
        Reason::All(children) | Reason::Any(children) => {
            children.iter().for_each(|c| seen_atoms(c, out))
        }
    }
}

pub(crate) fn atom_text(atom: &Atom) -> String {
    fn list<T: std::fmt::Display>(items: impl IntoIterator<Item = T>) -> String {
        format!(
            "[{}]",
            items
                .into_iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
    fn range(r: Option<&forge_core::version::VersionRange>) -> String {
        r.map(|r| format!(" {r}")).unwrap_or_default()
    }
    let arg = match atom {
        Atom::Files { globs, .. } | Atom::Sources(globs) => list(globs.patterns()),
        Atom::Content { files, pattern, .. } => format!("{} /{pattern}/", list(files.patterns())),
        Atom::Key(k) => {
            let at = k.at.as_str();
            if at.is_empty() {
                k.file.clone()
            } else {
                format!("{} {at}", k.file)
            }
        }
        Atom::Dep {
            names, range: r, ..
        } => format!("{}{}", names.join(" | "), range(r.as_ref())),
        Atom::Pin {
            manager, range: r, ..
        } => format!("{manager}{}", range(r.as_ref())),
        Atom::Declares(s) => s.to_string(),
        Atom::Library(e) | Atom::Published(e) => e.to_string(),
        Atom::Fact { fact, values, .. } => format!("{fact} = {}", values.join(" | ")),
        Atom::Packs(p) => list(p),
        Atom::Roles(r) => list(r),
        Atom::Rules(r) => list(r),
        Atom::Env { var, matches } => match matches {
            Some(m) => format!("{var} /{m}/"),
            None => var.clone(),
        },
        Atom::LocalFile { file, .. } => file.clone(),
    };
    format!("{} {arg}", atom.kind().as_str())
}

fn decision(b: &Binding, level: Level) -> String {
    if level == Level::User {
        return "user".to_owned();
    }
    match (&b.project, &b.person) {
        (ProjectSays::Undecided, _) => "undecided".to_owned(),
        (ProjectSays::Project(_), _) => "project".to_owned(),
        (ProjectSays::Personal(_), PersonSays::Takes(_)) => "personal, taken".to_owned(),
        (ProjectSays::Personal(_), PersonSays::Silent) => "personal".to_owned(),
        (ProjectSays::Off { reason, .. }, _) => format!("off: {reason}"),
    }
}

fn origin(p: &Provenance) -> &'static str {
    match p.file.origin() {
        Origin::Bundled => "bundled",
        Origin::Project => "project",
    }
}

fn kind_of(e: &Enforcement) -> String {
    match e {
        Enforcement::AstGrep(_) => "ast-grep".to_owned(),
        Enforcement::Grep(_) => "grep".to_owned(),
        Enforcement::Tool(t) => format!("tool {}", t.tool),
        Enforcement::Keys(_) => "keys".to_owned(),
        Enforcement::Files(_) => "files".to_owned(),
        Enforcement::Run(_) => "run".to_owned(),
    }
}

fn not_in_effect(n: &NotInEffect<'_>) -> String {
    match n {
        NotInEffect::EmptyRoles(roles) => {
            let r: Vec<&str> = roles.iter().map(|r| r.as_str()).collect();
            format!("the roles {} hold no file here", r.join(", "))
        }
        NotInEffect::CodesOff(off) => {
            let r: Vec<String> = off
                .iter()
                .map(|o| format!("{} off by {} ({})", o.code, o.pack, o.reason))
                .collect();
            format!("every code is switched off: {}", r.join(", "))
        }
        NotInEffect::ExtensionInactive(p) => format!("the pack {p} is not active here"),
        NotInEffect::NotConfigured(t) => format!("{t} is not configured here"),
        NotInEffect::StandIn(t) => format!("a stand-in for {t}, which is in effect here"),
    }
}

fn replaced_by(p: &Placement<'_>) -> Vec<String> {
    match p {
        Placement::Active { replaced, .. }
        | Placement::Inactive(Inactivity::Replaced(replaced)) => {
            replaced.iter().map(|r| r.by.to_string()).collect()
        }
        Placement::Inactive(_) => Vec::new(),
    }
}

fn overridden(p: &Provenance) -> Option<String> {
    p.overrides.as_ref().map(|_| p.file.shown().to_owned())
}

impl<'c> Sources<'_, '_, 'c> {
    fn level(&self) -> Level {
        self.plan.level()
    }

    fn packs(&self) -> Vec<PackLine> {
        let units = self.plan.facts().units();
        let mut out = Vec::new();
        for (id, state) in self.plan.activation().states() {
            match state {
                PackState::Active { cause, .. } => {
                    let reasons = match cause {
                        Cause::UserLevel => vec!["user level".to_owned()],
                        Cause::Added => vec!["added in forge.yaml".to_owned()],
                        Cause::AncestorOfAdded(child) => {
                            vec![format!("{child} is added in forge.yaml")]
                        }
                        Cause::Unconditional => vec!["no condition".to_owned()],
                        Cause::Condition(per_unit) => per_unit
                            .verdicts()
                            .iter()
                            .filter(|(_, v)| v.truth == Truth::True)
                            .map(|(u, v)| {
                                format!("when holds in {}: {}", units.get(*u), because(v))
                            })
                            .collect(),
                    };
                    out.push(PackLine::Active {
                        id: id.to_string(),
                        reasons,
                    });
                }
                PackState::Inactive(why) => {
                    // 168: status lists inactive project packs and inactive children of active packs; an inactive
                    // bundled root pack only in `forge explain`.
                    let project = self
                        .plan
                        .facts()
                        .catalog()
                        .pack(id)
                        .is_some_and(|p| p.provenance.file.origin() == Origin::Project);
                    let parent_active = id
                        .parent()
                        .is_some_and(|p| self.plan.activation().at(&p).is_some());
                    let why = match why {
                        Inactive::OtherLevel => continue,
                        Inactive::Removed => "removed in forge.yaml".to_owned(),
                        Inactive::UnderRemoved(p) => format!("{p} is removed in forge.yaml"),
                        Inactive::ParentInactive(p) => format!("{p} is not active"),
                        Inactive::Condition(per_unit) => per_unit
                            .first()
                            .map_or_else(|| "its condition does not hold".to_owned(), because),
                    };
                    let explain_only = !project && !parent_active && id.parent().is_none();
                    if !project && !parent_active && !explain_only {
                        continue;
                    }
                    out.push(PackLine::Inactive {
                        id: id.to_string(),
                        why,
                        explain_only,
                    });
                }
            }
        }
        out
    }

    /// Each enforcement of an active rule: enforced where it is in effect in some unit and its tools resolve there.
    fn rules(&self) -> (Vec<RuleLine>, Counts) {
        let facts = self.plan.facts();
        let mut lines = Vec::new();
        let mut counts = Counts::default();
        for r in self.plan.rules() {
            let active = r.placement.at().is_some() && r.binding.audience() != Audience::Nobody;
            let replaced = replaced_by(&r.placement);
            if !active && replaced.is_empty() {
                continue;
            }
            let mut enforcements = Vec::new();
            for (i, e) in r.rule.enforce.iter().enumerate() {
                let mut why = None;
                let mut enforced = false;
                for ru in &r.units {
                    let dir = facts.units().get(ru.unit).dir();
                    let Some(here) = ru.enforcements.get(i) else {
                        continue;
                    };
                    match &here.effect {
                        Effect::NotInEffect(n) => why = Some(not_in_effect(n)),
                        Effect::InEffect | Effect::SomeCodes { .. } => {
                            let missing = enforcement_tools(e).into_iter().find_map(|t| match self
                                .table
                                .get(t, dir)
                            {
                                Some(Err(u)) => Some(u.to_string()),
                                _ => None,
                            });
                            match missing {
                                Some(m) => why = Some(m),
                                None => enforced = true,
                            }
                        }
                    }
                }
                // 06.113: an unsatisfied audit leaves the rule not enforced by its tool, under the tool's reason.
                if let Enforcement::Tool(t) = e
                    && enforced
                    && matches!(
                        self.audits.get(&(r.rule.id.clone(), t.tool.clone())),
                        Some(forge_tools::audit::AuditStatus::Unsatisfied(_))
                    )
                {
                    enforced = false;
                    why = self
                        .specs
                        .get(&t.tool)
                        .and_then(|s| s.audit.as_ref())
                        .map(|a| a.unsatisfied.clone());
                }
                let why = if enforced {
                    None
                } else {
                    Some(why.unwrap_or_else(|| "not active here".to_owned()))
                };
                let audit = match e {
                    Enforcement::Tool(t) => Some(self.audit(&r.rule.id, &t.tool).0.to_owned()),
                    _ => None,
                };
                enforcements.push(EnforcementLine {
                    kind: kind_of(e),
                    enforced: why.is_none(),
                    why,
                    audit,
                });
            }
            if active {
                counts.active += 1;
                if enforcements.iter().any(|e| e.enforced) {
                    counts.enforced += 1;
                } else {
                    counts.not_enforced += 1;
                }
            }
            lines.push(RuleLine {
                deferred: self.deferred(r),
                id: r.rule.id.to_string(),
                kind: "rule",
                origin: origin(&r.rule.provenance),
                decision: decision(&r.binding, self.level()),
                units: r
                    .units
                    .iter()
                    .map(|u| facts.units().get(u.unit).dir().to_owned())
                    .collect(),
                enforcements,
                replaces: r.rule.replaces.iter().map(ToString::to_string).collect(),
                replaced_by: replaced,
                overridden_by: overridden(&r.rule.provenance),
            });
        }
        for p in self.plan.policies() {
            let replaced = replaced_by(&p.placement);
            if p.placement.at().is_none() && replaced.is_empty() {
                continue;
            }
            lines.push(RuleLine {
                id: p.policy.id.to_string(),
                kind: "policy",
                origin: origin(&p.policy.provenance),
                decision: decision(&p.binding, self.level()),
                units: Vec::new(),
                enforcements: Vec::new(),
                replaces: p.policy.replaces.iter().map(ToString::to_string).collect(),
                replaced_by: replaced,
                overridden_by: overridden(&p.policy.provenance),
                deferred: None,
            });
        }
        (lines, counts)
    }

    /// A rule's condition left to the run (03.13): its deferred atoms. A run atom reads nothing at plan time (03.5),
    /// so the line is the same on every machine; a machine fact's value is the facts section's (03.34).
    fn deferred(&self, r: &forge_model::PlannedRule<'c>) -> Option<String> {
        let ru = r
            .units
            .iter()
            .find(|u| matches!(u.gate, forge_model::Gate::Deferred(_)))?;
        let forge_model::Gate::Deferred(v) = &ru.gate else {
            return None;
        };
        // A machine fact is judged on this machine, as `not_applicable` does, and shows what it saw there.
        let at_run = self.loaded.root.as_ref().map(|root| {
            let machine = machine(self.ctx.world, root);
            let mut seen: Vec<(*const Atom, String)> = Vec::new();
            seen_atoms(
                &self.plan.judge_at_run(&machine).eval(&r.rule.when, ru.unit),
                &mut seen,
            );
            seen
        });
        let atoms: Vec<String> = v
            .deciding()
            .iter()
            .filter_map(|d| match &d.reason {
                Reason::Atom { atom, .. } => {
                    let seen = matches!(atom, Atom::Fact { .. })
                        .then(|| {
                            at_run
                                .iter()
                                .flatten()
                                .find(|(a, _)| std::ptr::eq(*a, *atom))
                                .map(|(_, s)| s)
                        })
                        .flatten();
                    Some(match seen {
                        Some(s) => format!("{}: {s}", atom_text(atom)),
                        None => atom_text(atom),
                    })
                }
                _ => None,
            })
            .collect();
        Some(format!("judged when it runs: {}", atoms.join("; ")))
    }

    /// A rule's tool enforcement's audit status (06.111), as the audits ran.
    fn audit(
        &self,
        rule: &forge_core::ids::RuleId,
        tool: &forge_core::ids::ToolId,
    ) -> (&'static str, Option<String>) {
        match self.audits.get(&(rule.clone(), tool.clone())) {
            Some(forge_tools::audit::AuditStatus::Satisfied) => ("satisfied", None),
            Some(
                s @ (forge_tools::audit::AuditStatus::Unsatisfied(why)
                | forge_tools::audit::AuditStatus::Skipped(why)
                | forge_tools::audit::AuditStatus::Unavailable(why)),
            ) => (s.word(), Some(why.clone())),
            None => (
                "skipped",
                Some("audits run at project level only".to_owned()),
            ),
        }
    }

    fn audits(&self) -> Vec<AuditLine> {
        let mut out = Vec::new();
        for r in self.plan.rules().filter(|r| r.placement.at().is_some()) {
            for e in &r.rule.enforce {
                if let Enforcement::Tool(t) = e
                    && self
                        .audits
                        .contains_key(&(r.rule.id.clone(), t.tool.clone()))
                {
                    let (status, why) = self.audit(&r.rule.id, &t.tool);
                    out.push(AuditLine {
                        rule: r.rule.id.to_string(),
                        tool: t.tool.to_string(),
                        status,
                        why,
                    });
                }
            }
        }
        out
    }

    /// Every decided or undecided item, active here (07.12, 07.24).
    fn decided(&self) -> Vec<(Decidable, &Binding)> {
        let mut items: Vec<(Decidable, &Binding)> = Vec::new();
        items.extend(
            self.plan
                .rules()
                .filter(|r| r.placement.at().is_some())
                .map(|r| (Decidable::Rule(r.rule.id.clone()), &r.binding)),
        );
        items.extend(
            self.plan
                .policies()
                .filter(|p| p.placement.at().is_some())
                .map(|p| (Decidable::Rule(p.policy.id.clone()), &p.binding)),
        );
        items.extend(
            self.plan
                .capabilities()
                .filter(|c| c.placement.at().is_some())
                .map(|c| (Decidable::Capability(c.capability.id.clone()), &c.binding)),
        );
        items.extend(
            self.plan
                .setups()
                .filter(|s| s.placement.at().is_some())
                .map(|s| (Decidable::Setup(s.setup.id.clone()), &s.binding)),
        );
        items
    }

    fn not_applicable(&self) -> Vec<WhyLine> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let machine = machine(self.ctx.world, root);
        let judge = self.plan.judge_at_run(&machine);
        let mut out = Vec::new();
        // 02.27: a project item of an inactive pack is not active because its pack is not.
        let project_rules = self
            .plan
            .rules()
            .filter(|r| r.rule.provenance.file.origin() == Origin::Project)
            .map(|r| (r.rule.id.to_string(), &r.placement));
        let project_policies = self
            .plan
            .policies()
            .filter(|p| p.policy.provenance.file.origin() == Origin::Project)
            .map(|p| (p.policy.id.to_string(), &p.placement));
        for (id, placement) in project_rules.chain(project_policies) {
            match placement {
                Placement::Inactive(Inactivity::PackInactive(pack)) => {
                    out.push(WhyLine {
                        id,
                        why: format!("pack {pack} is not active"),
                    });
                }
                // 03.11: its condition's failing branch, in one line.
                Placement::Inactive(Inactivity::Condition(per_unit)) => {
                    let why = per_unit
                        .first()
                        .map_or_else(|| "its condition does not hold".to_owned(), because);
                    out.push(WhyLine { id, why });
                }
                Placement::Inactive(Inactivity::Replaced(_)) | Placement::Active { .. } => {}
            }
        }
        for r in self.plan.rules().filter(|r| r.placement.at().is_some()) {
            for ru in &r.units {
                if let forge_model::Gate::Deferred(_) = ru.gate {
                    let v = judge.eval(&r.rule.when, ru.unit);
                    if !v.holds() {
                        out.push(WhyLine {
                            id: r.rule.id.to_string(),
                            why: because(&v),
                        });
                        break;
                    }
                }
            }
        }
        out
    }

    fn capabilities(&self) -> Option<CapabilitiesSection> {
        let caps = Capabilities::gather(
            self.plan,
            &TableHere {
                table: self.table,
                plan: self.plan,
            },
        );
        if caps.active().is_empty() {
            return None;
        }
        let world = self.ctx.world;
        let selector = if world.env.capabilities() == Switch::Off {
            OffReason::SwitchedOff.to_string()
        } else {
            match SelectorConfig::load(world.home.selector_configuration().as_deref()) {
                Err(e) => e.to_string(),
                Ok(config) => match SelectorStore::new(&world.home).state(&config.disclosure()) {
                    Ok(SelectorState::On(_)) => "on".to_owned(),
                    Ok(SelectorState::Off(why)) => why.to_string(),
                    Err(e) => e.to_string(),
                },
            }
        };
        let counts = CapabilityLog::new(&world.home, &self.loaded.repo)
            .counts()
            .unwrap_or_default();
        let active = caps
            .active()
            .iter()
            .map(|a| {
                let c = counts.get(a.id()).copied().unwrap_or_default();
                CapabilityLine {
                    id: a.id().to_string(),
                    delivery: match a.deliver() {
                        Deliver::Inject => "inject",
                        Deliver::OnDemand => "on-demand",
                    },
                    available: match &a.availability {
                        Availability::Available => "available".to_owned(),
                        Availability::Unavailable(m) => m
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join("; "),
                    },
                    selected: c.selected,
                    decided: c.decided,
                    loaded: c.loaded,
                }
            })
            .collect();
        let inactive = self
            .plan
            .capabilities()
            .filter(|c| caps.get(&c.capability.id).is_none())
            .filter_map(|c| {
                let why = match (&c.placement, &c.binding.project) {
                    (_, ProjectSays::Off { reason, .. }) => format!("off: {reason}"),
                    (Placement::Active { .. }, _) => "personal, not taken".to_owned(),
                    (Placement::Inactive(Inactivity::Condition(per_unit)), _) => per_unit
                        .first()
                        .map_or_else(|| "its condition does not hold".to_owned(), because),
                    (Placement::Inactive(Inactivity::Replaced(r)), _) => {
                        format!(
                            "replaced by {}",
                            r.iter()
                                .map(|x| x.by.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                    (Placement::Inactive(Inactivity::PackInactive(_)), _) => return None,
                };
                Some(WhyLine {
                    id: c.capability.id.to_string(),
                    why,
                })
            })
            .collect();
        Some(CapabilitiesSection {
            selector,
            active,
            inactive,
        })
    }

    fn setups(&self) -> SetupsSection {
        let mut open: Vec<WhyLine> = self
            .setups
            .iter()
            .map(|p| WhyLine {
                id: p.setup.to_string(),
                why: p.question(),
            })
            .collect();
        // 05.73: an include the change set proposes is an open setup too.
        for c in self.prepared.changes.changes() {
            if let forge_apply::Consent::Proposal(forge_apply::Proposal::Include(setup)) =
                &c.consent
                && !open.iter().any(|o| o.id == setup.to_string())
            {
                open.push(WhyLine {
                    id: setup.to_string(),
                    why: format!("add forge's include to {}", c.path),
                });
            }
        }
        let notes = self
            .prepared
            .built
            .desired
            .includes
            .iter()
            .filter(|i| {
                matches!(
                    self.loaded.config.decisions.get(&Decidable::Setup(i.setup.clone())),
                    Some(forge_packs::model::project::Decision::Off(_))
                )
            })
            .map(|i| {
                format!(
                    "{}: declined, so {}'s audit is unsatisfied for the rules that need {}'s include (config)",
                    i.setup, i.tool, i.file
                )
            })
            .collect();
        SetupsSection { open, notes }
    }

    fn roles(&self) -> Vec<RoleLine> {
        let facts = self.plan.facts();
        let used: BTreeSet<String> = self
            .prepared
            .built
            .desired
            .meta
            .as_ref()
            .map(|m| m.roles.keys().cloned().collect())
            .unwrap_or_default();
        facts
            .roles()
            .all()
            .filter(|r| used.contains(r.name().as_str()))
            .map(|r| RoleLine {
                role: r.name().to_string(),
                empty: !facts
                    .files()
                    .paths()
                    .iter()
                    .any(|f| r.matches(facts.files(), facts.units(), f)),
                notes: r.notes().to_vec(),
                patterns: r
                    .patterns()
                    .iter()
                    .map(|p| RolePatternLine {
                        pattern: match p.polarity {
                            Polarity::Include => p.glob.clone(),
                            Polarity::Exclude => format!("!{}", p.glob),
                        },
                        from: match &p.source {
                            PatternSource::Default => "default".to_owned(),
                            PatternSource::Config(path) => path.clone(),
                            PatternSource::PartOf(role) => format!("part of {role}"),
                            PatternSource::ProjectConfig => "forge.yaml".to_owned(),
                        },
                    })
                    .collect(),
            })
            .collect()
    }

    fn tools(&self) -> ToolsSection {
        let missing = self
            .table
            .iter()
            .filter_map(|(tool, unit, r)| match r {
                Err(Unavailable::NoTool { .. }) | Ok(_) => None,
                Err(u) => Some(MissingTool {
                    tool: tool.to_string(),
                    unit: unit.to_owned(),
                    why: u.to_string(),
                }),
            })
            .collect();
        let locked = self
            .prepared
            .changes
            .record_before()
            .meta
            .as_ref()
            .map(|m| m.tools.clone())
            .unwrap_or_default();
        let mut pins = Vec::new();
        for spec in self.specs.iter() {
            let forge = spec.pin.as_ref().map(|p| p.version.to_string());
            let lock = locked.get(spec.id().as_str()).cloned();
            if lock.is_some() && lock != forge {
                pins.push(PinLine {
                    tool: spec.id().to_string(),
                    locked: lock,
                    forge,
                });
            }
        }
        let replaced_tools = self
            .plan
            .facts()
            .catalog()
            .tools()
            .filter(|t| t.provenance.overrides.is_some())
            .map(|t| ReplacedTool {
                tool: t.id.to_string(),
                file: t.provenance.file.shown().to_owned(),
            })
            .collect();
        let mut versions = self.table.version_lines(self.specs);
        versions.extend(self.unenforced_by_version());
        ToolsSection {
            missing,
            versions,
            pins,
            replaced_tools,
        }
    }

    /// 06.42: each installed release that no tool file covers, or that cannot do an operation an active rule
    /// calls, with the rules it leaves not enforced.
    fn unenforced_by_version(&self) -> Vec<String> {
        use forge_tools::ops::{OpCall, Refusal, bind_resolved};
        let facts = self.plan.facts();
        let mut by_line: std::collections::BTreeMap<String, BTreeSet<String>> =
            std::collections::BTreeMap::new();
        for r in self.plan.rules().filter(|r| r.placement.at().is_some()) {
            for e in &r.rule.enforce {
                let Enforcement::Run(run) = e else { continue };
                let actions = [
                    Some(&run.whole),
                    run.files.as_ref(),
                    run.format_stdin.as_ref(),
                ];
                for a in actions.into_iter().flatten() {
                    let forge_packs::model::items::Action::Tool { tool, op, args } = a else {
                        continue;
                    };
                    for ru in &r.units {
                        let dir = facts.units().get(ru.unit).dir();
                        let head = match self.table.get(tool, dir) {
                            Some(Ok(resolved)) => {
                                let call = OpCall {
                                    tool: tool.clone(),
                                    op: op.clone(),
                                    args: args.clone(),
                                };
                                match bind_resolved(self.specs, resolved.clone(), &call) {
                                    Err(Refusal::NotCovered {
                                        tool,
                                        version,
                                        oldest,
                                    }) => covered_line(&tool, &version, oldest.as_ref()),
                                    Err(Refusal::Cannot {
                                        tool,
                                        version,
                                        op,
                                        need,
                                    }) => {
                                        let need = need
                                            .map(|n| format!(" (it needs {tool} {n} or later)"))
                                            .unwrap_or_default();
                                        format!("{tool} {version} cannot {op}{need}")
                                    }
                                    _ => continue,
                                }
                            }
                            Some(Err(Unavailable::NotCovered {
                                tool,
                                version,
                                oldest,
                            })) => covered_line(tool, version, oldest.as_ref()),
                            _ => continue,
                        };
                        by_line
                            .entry(head)
                            .or_default()
                            .insert(r.rule.id.to_string());
                    }
                }
            }
        }
        by_line
            .into_iter()
            .map(|(head, rules)| {
                format!(
                    "{head}: {} not enforced",
                    rules.into_iter().collect::<Vec<_>>().join(", ")
                )
            })
            .collect()
    }

    fn servers(&self) -> Vec<ServerLine> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let world = self.ctx.world;
        let facts = self.plan.facts();
        let starter = Starter {
            proc: &world.proc,
            clock: &world.clock,
            servers: world.env.servers(),
            forge: self.ctx.exe,
            supervision: &SUPERVISION,
            waits: &WAITS,
        };
        let mut names: Vec<(ServerName, String)> = Vec::new();
        let mut seen = BTreeSet::new();
        for lang in facts.catalog().ecosystems().languages.values() {
            let Some((tool, _)) = &lang.types else {
                continue;
            };
            if self.specs.get(tool).is_none() {
                continue;
            }
            let Some(at) = self.plan.activation().at(&lang.pack) else {
                continue;
            };
            for unit in at.units(facts.units()) {
                let dir = facts.units().get(unit).dir().to_owned();
                if seen.insert(dir.clone()) {
                    names.push((
                        ServerName::Types { unit: dir.clone() },
                        forge_services::types::client::label(&dir),
                    ));
                }
            }
        }
        // The LSP hubs and MCP servers of the tools the plan resolves (06.119, R134).
        let used: BTreeSet<&forge_core::ids::ToolId> =
            self.table.iter().map(|(t, _, _)| t).collect();
        let mut lsp = BTreeSet::new();
        let mut mcp = BTreeSet::new();
        for tool in facts.catalog().tools().filter(|t| used.contains(&t.id)) {
            let Some(serve) = tool.serve.as_ref().map(|s| s.value()) else {
                continue;
            };
            let langs = serve
                .pointer("/lsp/languages")
                .and_then(serde_json::Value::as_array);
            for l in langs
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                lsp.insert(l.to_owned());
            }
            if let Some(server) = serve
                .pointer("/mcp/server")
                .and_then(serde_json::Value::as_str)
            {
                mcp.insert(server.to_owned());
            }
        }
        for l in lsp {
            if let Ok(language) = forge_core::ids::PathComponent::parse(&l) {
                names.push((
                    ServerName::Lsp { language },
                    format!("the {l} language server"),
                ));
            }
        }
        for m in mcp {
            if let Ok(server) = forge_core::ids::PathComponent::parse(&m) {
                names.push((ServerName::Mcp { server }, format!("the {m} MCP server")));
            }
        }
        let mut out = Vec::new();
        for (name, label) in names {
            let Ok(place) = Place::of(&world.home, root, &name, &world.env.tmpdir()) else {
                continue;
            };
            let status = starter.status(&place, &label);
            let state = status.state;
            let why = match &state {
                forge_services::lifecycle::State::Failed { why, .. }
                | forge_services::lifecycle::State::GaveUp { why } => Some(why.clone()),
                _ => None,
            };
            out.push(ServerLine {
                name: name.to_string(),
                state: state.name(),
                why,
                notes: status
                    .notes
                    .into_iter()
                    .map(|t| Note::new(forge_core::output::NoteKind::Machine, t))
                    .collect(),
            });
        }
        out
    }

    fn commit_check(&self) -> CommitCheck {
        let record = self.prepared.changes.record_before();
        let desired = &self.prepared.built.desired;
        let installed = record.items.iter().find_map(|(_, r)| match r {
            Recorded::Block { file, manager, .. } => Some(format!("installed ({manager}: {file})")),
            Recorded::File { path, .. }
                if desired.files.iter().any(|f| {
                    &f.path == path && f.mode == forge_apply::artifact::FileMode::Executable
                }) =>
            {
                Some(format!("installed ({path})"))
            }
            _ => None,
        });
        let proposed = !desired.blocks.is_empty()
            || desired
                .files
                .iter()
                .any(|f| f.mode == forge_apply::artifact::FileMode::Executable);
        match installed {
            Some(state) => CommitCheck {
                installed: true,
                state,
            },
            None if proposed => CommitCheck {
                installed: false,
                state: "not installed (forge apply --pre-commit installs it)".to_owned(),
            },
            None => CommitCheck {
                installed: false,
                state: "not installed (git runs hooks from outside the repository)".to_owned(),
            },
        }
    }

    fn ci(&self) -> Vec<String> {
        let Some(root) = &self.loaded.root else {
            return Vec::new();
        };
        let branch = self
            .ctx
            .world
            .git
            .repo(root)
            .default_branch()
            .ok()
            .flatten()
            .unwrap_or_else(|| "main".to_owned());
        let branch = branch.strip_prefix("origin/").unwrap_or(&branch).to_owned();
        vec![
            format!("claude-forge check --since origin/{branch}"),
            "claude-forge check --all".to_owned(),
        ]
    }
}

fn covered_line(
    tool: &forge_core::ids::ToolId,
    version: &impl std::fmt::Display,
    oldest: Option<&impl std::fmt::Display>,
) -> String {
    match oldest {
        Some(o) => format!(
            "{tool} {version}: no Forge tool file covers it (Forge drives {tool} {o} and later)"
        ),
        None => format!("{tool} {version}: no Forge tool file covers it"),
    }
}

/// The changes of a change set, each as `forge diff` shows it.
pub(crate) fn change_lines(cs: &ChangeSet) -> Vec<ChangeLine> {
    cs.changes()
        .iter()
        .map(|c| {
            let after = match &c.after {
                forge_apply::After::Text { text, .. } => Some(text.as_str()),
                forge_apply::After::Deleted | forge_apply::After::DirDeleted => None,
            };
            let kind: Vec<String> = c.edits.iter().map(edit_kind).collect();
            let mut path = c.path.to_string();
            if c.audience == ApplyAudience::Machine {
                path.push_str(" (this machine, not committed)");
            }
            // The marker is shown in the diff's header too: text output shows it (10.9).
            ChangeLine {
                diff: unified(&path, c.before.as_deref(), after),
                path,
                ownership: ownership(c.ownership),
                kind: kind.join(", "),
            }
        })
        .collect()
}

fn ownership(o: Ownership) -> &'static str {
    match o {
        Ownership::Owned => "owned",
        Ownership::Entry => "entry",
        Ownership::Block => "block",
        Ownership::Included => "included",
        Ownership::Runtime => "runtime",
        Ownership::SetupWritten => "setup-written",
    }
}

fn edit_kind(e: &Edit) -> String {
    match e {
        Edit::WriteFile => "write".to_owned(),
        Edit::DeleteFile => "delete".to_owned(),
        Edit::AddEntry { key, .. } => format!("add {}", key.segments().join(".")),
        Edit::RemoveEntry { key, .. } => format!("remove {}", key.segments().join(".")),
        Edit::AddBlock { manager } => format!("add {manager} block"),
        Edit::RemoveBlock { manager } => format!("remove {manager} block"),
        Edit::AddInclude { tool, .. } => format!("add {tool} include"),
        Edit::RemoveInclude { tool, .. } => format!("remove {tool} include"),
        Edit::DeleteRuntime => "delete runtime directory".to_owned(),
    }
}

/// The report of one level.
pub(crate) fn build(s: Sources<'_, '_, '_>) -> Report {
    let (rules, counts) = s.rules();
    let project = s.level() == Level::Project;
    let mut undecided = Vec::new();
    let mut personal = Vec::new();
    let mut off = Vec::new();
    if project {
        for (id, b) in s.decided() {
            match (&b.project, &b.person) {
                (ProjectSays::Undecided, _) => undecided.push(id.to_string()),
                (ProjectSays::Personal(_), p) => {
                    personal.push(PersonalLine {
                        id: id.to_string(),
                        taken: matches!(p, PersonSays::Takes(_)),
                    });
                }
                (ProjectSays::Off { reason, .. }, _) => off.push(WhyLine {
                    id: id.to_string(),
                    why: reason.clone(),
                }),
                (ProjectSays::Project(_), _) => {}
            }
        }
    }
    let record: &Record = s.prepared.changes.record_before();
    let mut notes = s.notes.clone();
    notes.extend(
        s.prepared
            .built
            .warnings
            .iter()
            .map(|w| Note::new(forge_core::output::NoteKind::Config, w.clone())),
    );
    let setups = s.setups();
    // 05.90: a declined include setup's line is a `config` note too.
    notes.extend(
        setups
            .notes
            .iter()
            .map(|t| Note::new(forge_core::output::NoteKind::Config, t.clone())),
    );
    // 11.10: one note per kind, `about` and text, whichever source said it.
    let mut said = forge_core::output::Output::default();
    notes.into_iter().for_each(|n| said.note(n));
    let notes = said.notes;
    Report {
        forge: ForgeLine {
            version: FORGE_VERSION.to_owned(),
            level: if project { "project" } else { "user" },
            base: s.loaded.base().display().to_string(),
            applied_with: record.applied_with().map(str::to_owned),
        },
        counts,
        packs: s.packs(),
        rules,
        undecided,
        personal,
        off,
        not_applicable: s.not_applicable(),
        capabilities: s.capabilities(),
        setups,
        roles: s.roles(),
        audits: s.audits(),
        tools: s.tools(),
        servers: s.servers(),
        commit_check: if project {
            s.commit_check()
        } else {
            CommitCheck {
                installed: false,
                state: "not at user level".to_owned(),
            }
        },
        ci: s.ci(),
        changes: change_lines(&s.prepared.changes),
        drift: s
            .prepared
            .changes
            .drift()
            .iter()
            .map(ToString::to_string)
            .collect(),
        notes,
    }
}

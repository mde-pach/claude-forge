//! Building the [`Report`] once from the plan, the decisions, the record, the change set and this machine
//! (11.17). Nothing here decides anything: every value is read from the concept that owns it.

mod machine;
mod rules;
mod tools;

use forge_apply::setup::SetupProposal;
use forge_apply::{Audience as ApplyAudience, Change, ChangeSet, Record};
use forge_core::FORGE_VERSION;
use forge_core::lines::unified;
use forge_core::output::Note;
use forge_project::ProjectServer;
use forge_project::model::{
    Binding, Cause, Decisions, Inactive, Inactivity, PackState, PerUnit, PersonSays, Plan, ProjectSays, Reason, Truth,
    Verdict,
};
use forge_project::packs::Origin;
use forge_project::packs::ids::Decidable;
use forge_project::packs::model::condition::Atom;
use forge_project::packs::model::items::Level;
use forge_tools::audit::AuditStatus;
use forge_tools::{Resolutions, ToolSpecs};

use super::{
    AcceptedLine, AuditLine, ChangeLine, CommitCheck, ForgeLine, MoveLine, MoveState, PackLine, PersonalLine,
    ProgressLine, Report, Section, SetupsSection, WhyLine,
};
use crate::context::Context;
use crate::pipeline::Prepared;
use crate::project::Opened;

/// What a report is read from.
pub(crate) struct Sources<'a, 'f, 'c> {
    pub(crate) ctx: &'a Context<'a>,
    pub(crate) opened: &'a Opened<'c>,
    pub(crate) plan: &'a Plan<'f, 'c>,
    /// The decisions the plan was built with.
    pub(crate) decisions: &'a Decisions<'c>,
    pub(crate) prepared: &'a Prepared,
    pub(crate) table: &'a Resolutions<'a>,
    /// The MCP servers the project has (10.32).
    pub(crate) servers: &'a [ProjectServer<'c>],
    pub(crate) specs: &'a ToolSpecs,
    pub(crate) setups: &'a [SetupProposal],
    pub(crate) notes: Vec<Note>,
    /// The audits run for this report (06.104).
    pub(crate) audits: &'a crate::audit::Audits,
    /// Each unit's environment (03.70).
    pub(crate) environments: Vec<String>,
    /// This machine, its units' environments found: what judges run atoms.
    pub(crate) machine: &'a crate::wiring::WithEnvironments<'a>,
}

/// Why an item is inactive, in one line: the one text of each [`Inactivity`] (03.11: a condition's failing branch).
pub(crate) fn inactivity(why: &Inactivity<'_>) -> String {
    match why {
        Inactivity::PackInactive(pack) => format!("pack {pack} is not active"),
        Inactivity::Condition(per_unit) => fails(per_unit),
        Inactivity::Replaced(by) => {
            format!("replaced by {}", by.iter().map(|r| r.by.to_string()).collect::<Vec<_>>().join(", "))
        }
        Inactivity::OutsideSpan(miss) => miss.to_string(),
    }
}

/// Why a condition holds in no unit: the failing branch of its first.
pub(crate) fn fails(per_unit: &PerUnit<'_>) -> String {
    per_unit.first().map_or_else(|| "its condition does not hold".to_owned(), because)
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
    if parts.is_empty() { "its condition".to_owned() } else { parts.join("; ") }
}

/// Every atom of a verdict's tree with what it saw.
fn seen_atoms(v: &Verdict<'_>, out: &mut Vec<(*const Atom, String)>) {
    match &v.reason {
        Reason::Atom { atom, seen, .. } => out.push((std::ptr::from_ref(*atom), seen.to_string())),
        Reason::Not(child) => seen_atoms(child, out),
        Reason::All(children) | Reason::Any(children) => children.iter().for_each(|c| seen_atoms(c, out)),
    }
}

/// An atom with its argument, as written in a condition (03.11): `files [never.flag]`, `env ACME_X`.
pub(crate) fn atom_text(atom: &Atom) -> String {
    fn list<T: std::fmt::Display>(items: impl IntoIterator<Item = T>) -> String {
        format!("[{}]", items.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "))
    }
    fn range(r: Option<&forge_core::version::VersionRange>) -> String {
        r.map(|r| format!(" {r}")).unwrap_or_default()
    }
    let arg = match atom {
        Atom::Files { globs, .. } | Atom::Sources(globs) => list(globs.patterns()),
        Atom::Content { files, pattern, .. } => format!("{} /{pattern}/", list(files.patterns())),
        Atom::Key(k) => {
            let at = k.at.to_string();
            if at.is_empty() { k.file.clone() } else { format!("{} {at}", k.file) }
        }
        Atom::Dep { names, range: r, .. } => format!("{}{}", names.join(" | "), range(r.as_ref())),
        Atom::Declares(s) => s.to_string(),
        Atom::Library(e) | Atom::Published(e) => e.to_string(),
        Atom::Fact { fact, values, .. } => format!("{fact} = {}", values.join(" | ")),
        Atom::Packs(p) => list(p),
        Atom::Roles(r) => list(r),
        Atom::Rules(r) => list(r),
        Atom::Configured(t) => list(t),
        Atom::Env { var, matches } => match matches {
            Some(m) => format!("{var} /{m}/"),
            None => var.clone(),
        },
        Atom::LocalFile { file, .. } => file.clone(),
        Atom::Environment(e) => e.to_string(),
        Atom::Unit(k) => list(k),
    };
    format!("{} {arg}", atom.kind().as_str())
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
                    out.push(PackLine::Active { id: id.to_string(), reasons: active_reasons(units, cause) });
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
                    let parent_active = id.parent().is_some_and(|p| self.plan.activation().at(&p).is_some());
                    let why = match why {
                        Inactive::OtherLevel => continue,
                        Inactive::Removed => "removed in forge.yaml".to_owned(),
                        Inactive::UnderRemoved(p) => format!("{p} is removed in forge.yaml"),
                        Inactive::ParentInactive(p) => format!("{p} is not active"),
                        Inactive::Condition(per_unit) => fails(per_unit),
                    };
                    let explain_only = !project && !parent_active && id.parent().is_none();
                    if !project && !parent_active && !explain_only {
                        continue;
                    }
                    out.push(PackLine::Inactive { id: id.to_string(), why, explain_only });
                }
            }
        }
        out
    }

    /// The accept entries, in `forge.yaml`'s order (07.29).
    fn accepted(&self) -> Vec<AcceptedLine> {
        let entries = &self.decisions.project().accept;
        entries
            .iter()
            .map(|a| AcceptedLine {
                rule: a.rule.to_string(),
                file: a.file.as_ref().map(|g| g.patterns().collect::<Vec<_>>().join(", ")),
                text: a.text.clone(),
                reason: a.reason.clone(),
            })
            .collect()
    }

    /// Every decided or undecided item, active here (07.12, 07.24).
    fn decided(&self) -> Vec<(Decidable, &Binding)> {
        let mut items: Vec<(Decidable, &Binding)> = Vec::new();
        items.extend(
            self.plan.rules().filter(|r| r.is_active()).map(|r| (Decidable::Rule(r.rule.id.clone()), &r.binding)),
        );
        items.extend(
            self.plan.policies().filter(|p| p.is_active()).map(|p| (Decidable::Rule(p.policy.id.clone()), &p.binding)),
        );
        items.extend(
            self.plan
                .capabilities()
                .filter(|c| c.is_active())
                .map(|c| (Decidable::Capability(c.capability.offer.id.clone()), &c.binding)),
        );
        items.extend(
            self.plan
                .catalogues()
                .filter(|c| c.is_active())
                .map(|c| (Decidable::Catalogue(c.catalogue.id.clone()), &c.binding)),
        );
        items.extend(
            self.plan.setups().filter(|s| s.is_active()).map(|s| (Decidable::Setup(s.setup.id.clone()), &s.binding)),
        );
        items
    }
}

/// The changes of a change set, each as `forge diff` shows it.
pub(crate) fn change_lines(cs: &ChangeSet) -> Vec<ChangeLine> {
    cs.changes().iter().map(change_line).collect()
}

/// A change as `forge diff` shows it.
pub(crate) fn change_line(c: &Change) -> ChangeLine {
    let kind: Vec<String> = c.edits.iter().map(ToString::to_string).collect();
    let mut path = c.path.to_string();
    if c.audience == ApplyAudience::Machine {
        path.push_str(" (this machine, not committed)");
    }
    // The marker is shown in the diff's header too: text output shows it (10.9).
    ChangeLine {
        diff: unified(&path, c.before.as_deref(), c.after.text()),
        path,
        ownership: c.ownership.into(),
        kind: kind.join(", "),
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
                    let (taken, off) = match p {
                        PersonSays::Takes(_) => (true, None),
                        PersonSays::Leaves(reason) => (false, Some(reason.clone())),
                        PersonSays::Silent => (false, None),
                    };
                    personal.push(PersonalLine { id: id.to_string(), taken, off });
                }
                // the person takes what the project left off: it binds them (07.21)
                (ProjectSays::Off { .. }, PersonSays::Takes(_)) => {
                    personal.push(PersonalLine { id: id.to_string(), taken: true, off: None });
                }
                (ProjectSays::Off { reason, .. }, _) => off.push(WhyLine { id: id.to_string(), why: reason.clone() }),
                (ProjectSays::Project(_), _) => {}
            }
        }
    }
    let record: &Record = s.prepared.changes.record_before();
    let mut notes = s.notes.clone();
    notes.extend(s.prepared.built.warnings.iter().map(|w| Note::new(forge_core::output::NoteKind::Config, w.clone())));
    let setups = s.setups();
    // 05.90: a declined include setup's line is a `config` note too.
    notes.extend(setups.notes.iter().map(|t| Note::new(forge_core::output::NoteKind::Config, t.clone())));
    // 11.10: one note per kind, `about` and text, whichever source said it.
    let mut said = forge_core::output::Output::default();
    notes.into_iter().for_each(|n| said.note(n));
    let notes = said.notes;
    let moves = s.moves();
    let audits = s.audits();
    let commit_check = if project {
        s.commit_check()
    } else {
        CommitCheck { installed: false, state: "not at user level".to_owned() }
    };
    let sections = [
        Some(Section::Forge(ForgeLine {
            version: FORGE_VERSION.to_owned(),
            level: if project { "project" } else { "user" },
            base: s.opened.base().display().to_string(),
            applied_with: record.applied_with().map(ToString::to_string),
        })),
        Some(Section::Counts(counts)),
        project.then(|| Section::Progress(progress(&undecided, &moves, &setups, &audits, &commit_check))),
        Some(Section::Packs(s.packs())),
        Some(Section::Rules(rules)),
        Some(Section::Undecided(undecided)),
        Some(Section::Personal(personal)),
        Some(Section::Off(off)),
        Some(Section::Accepted(s.accepted())),
        Some(Section::NotApplicable(s.not_applicable())),
        Some(Section::Capabilities(s.capabilities())),
        Some(s.catalogues()).filter(|c| !c.is_empty()).map(Section::Catalogues),
        Some(Section::Moves(moves)),
        Some(Section::Setups(setups)),
        Some(Section::Roles(s.roles())),
        Some(Section::Audits(audits)),
        Some(Section::Tools(s.tools())),
        Some(Section::Servers(s.servers())),
        Some(Section::CommitCheck(commit_check)),
        Some(Section::Ci(s.ci())),
        Some(Section::Changes(change_lines(&s.prepared.changes))),
        Some(Section::Drift(s.prepared.changes.drift().iter().map(ToString::to_string).collect())),
        Some(Section::Notes(notes)),
    ];
    Report(sections.into_iter().flatten().collect())
}

/// The named states (11.45), in order, each with why it does not hold.
fn progress(
    undecided: &[String],
    moves: &[MoveLine],
    setups: &SetupsSection,
    audits: &[AuditLine],
    commit_check: &CommitCheck,
) -> Vec<ProgressLine> {
    let left = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}"));
    let open_moves = moves.iter().filter(|m| matches!(m.state, MoveState::Open { .. })).count();
    let unsatisfied = audits.iter().filter(|a| matches!(a.status, AuditStatus::Unsatisfied(_))).count();
    let states = [
        ("every rule decided", left(undecided.len(), "undecided")),
        ("every setup complete", left(setups.open.len(), "open")),
        ("every audit satisfied", left(unsatisfied, "unsatisfied")),
        ("every move taken or declined", left(open_moves, "open")),
        ("commit check on", (!commit_check.installed).then(|| commit_check.state.clone())),
    ];
    states.into_iter().map(|(state, why)| ProgressLine { state, holds: why.is_none(), why }).collect()
}

/// Why an active pack is active, as the `packs` section says it (also apply's `w`, 07.38).
pub(crate) fn active_reasons(units: &forge_project::model::Units, cause: &Cause) -> Vec<String> {
    match cause {
        Cause::Added => vec!["added in forge.yaml".to_owned()],
        Cause::AncestorOfAdded(child) => vec![format!("{child} is added in forge.yaml")],
        Cause::Unconditional => vec!["no condition".to_owned()],
        Cause::Condition(per_unit) => per_unit
            .verdicts()
            .iter()
            .filter(|(_, v)| v.truth == Truth::True)
            .map(|(u, v)| format!("when holds in {}: {}", units.get(*u), because(v)))
            .collect(),
    }
}

//! Decisions (spec 07): who each rule, policy, capability and setup binds, from `forge.yaml`'s `decisions` and the
//! personal file; and the `accept` entries that set single findings aside.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::output::Finding;
use forge_packs::ids::Decidable;
use forge_packs::model::Owner;
use forge_packs::model::project::{Accept, Decision, PersonalDecision};
use forge_packs::{PersonalConfig, ProjectConfig};

/// What the project's `forge.yaml` says of an item (07.9–07.12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectSays {
    /// No deciding entry: it binds as `project` and is listed as undecided (07.12).
    Undecided,
    /// `project`, by this entry (the item's id or an enclosing pack's, 07.10).
    Project(Decidable),
    /// `personal`, by this entry.
    Personal(Decidable),
    /// `off`, by this entry, with its reason.
    Off {
        /// The deciding entry.
        by: Decidable,
        /// The reason.
        reason: String,
    },
}

/// What this person's personal file says of an item (07.20–07.22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonSays {
    /// The person takes it, by this entry (the item's id or an enclosing pack's).
    Takes(Decidable),
    /// The person leaves it out of what they take, by the nearest entry, with this reason (07.21).
    Leaves(String),
    /// The personal file does not name it.
    Silent,
}

impl PersonSays {
    /// What a personal file of these decisions says of an item (07.21).
    pub fn of(decisions: &BTreeMap<Decidable, PersonalDecision>, item: &Decidable, owner: &Owner) -> PersonSays {
        match nearest(decisions, item, owner) {
            None => PersonSays::Silent,
            Some((by, PersonalDecision::Personal)) => PersonSays::Takes(by),
            Some((_, PersonalDecision::Off(reason))) => PersonSays::Leaves(reason.clone()),
        }
    }
}

/// The entry of `decisions` deciding an item: its own id's, else its nearest enclosing pack's (07.10).
fn nearest<'d, D>(
    decisions: &'d BTreeMap<Decidable, D>,
    item: &Decidable,
    owner: &Owner,
) -> Option<(Decidable, &'d D)> {
    let packs = owner.pack().into_iter().flat_map(|p| std::iter::once(p.clone()).chain(p.ancestors()));
    let mut entries = std::iter::once(item.clone()).chain(packs.map(Decidable::Pack));
    entries.find_map(|e| decisions.get(&e).map(|d| (e, d)))
}

/// Who an item binds (07.14–07.19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The project's decision.
    pub project: ProjectSays,
    /// This person's.
    pub person: PersonSays,
}

/// Whom an item binds, once both files are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Audience {
    /// Everyone: every session, the commit check, CI, the lock (07.14).
    Everyone,
    /// Only this person's sessions and commit checks (07.15, 07.21); never CI or the lock.
    ThisPerson,
    /// Nobody here (`off`, or `personal` and not taken).
    Nobody,
}

impl Binding {
    /// Whom it binds (07.14–07.18, 07.21).
    pub fn audience(&self) -> Audience {
        match (&self.project, &self.person) {
            (ProjectSays::Undecided | ProjectSays::Project(_), _) => Audience::Everyone,
            (ProjectSays::Personal(_) | ProjectSays::Off { .. }, PersonSays::Takes(_)) => Audience::ThisPerson,
            (ProjectSays::Personal(_) | ProjectSays::Off { .. }, PersonSays::Leaves(_) | PersonSays::Silent) => {
                Audience::Nobody
            }
        }
    }

    /// Whether it binds the project, as the `rules` atom counts it (`project` or undecided, 05.68).
    pub fn binds_project(&self) -> bool {
        self.audience() == Audience::Everyone
    }

    /// Whether a setup with this binding is proposed (07.19): decided `project` or undecided.
    pub fn proposes(&self) -> bool {
        matches!(self.project, ProjectSays::Undecided | ProjectSays::Project(_))
    }
}

/// `forge.yaml` and the personal file, read against the catalog.
#[derive(Debug, Clone, Copy)]
pub struct Decisions<'a> {
    project: &'a ProjectConfig,
    personal: &'a PersonalConfig,
}

impl<'a> Decisions<'a> {
    /// The decisions of `forge.yaml` (`ProjectConfig::default()` when there is none, 07.1) and of this person's
    /// file (`PersonalConfig::default()` when there is none, as in CI).
    pub fn new(project: &'a ProjectConfig, personal: &'a PersonalConfig) -> Decisions<'a> {
        Decisions { project, personal }
    }

    /// No decisions: the user level (07.5), where every active item binds the person.
    pub fn none() -> Decisions<'static> {
        static PROJECT: ProjectConfig = ProjectConfig {
            add: BTreeSet::new(),
            remove: BTreeSet::new(),
            decisions: BTreeMap::new(),
            accept: Vec::new(),
            roles: BTreeMap::new(),
            settings: BTreeMap::new(),
            notes: Vec::new(),
        };
        static PERSONAL: PersonalConfig = PersonalConfig { decisions: BTreeMap::new(), notes: Vec::new() };
        Decisions { project: &PROJECT, personal: &PERSONAL }
    }

    /// `forge.yaml`, as read.
    pub fn project(&self) -> &'a ProjectConfig {
        self.project
    }

    /// This person's file, as read.
    pub fn personal(&self) -> &'a PersonalConfig {
        self.personal
    }

    /// Who an item binds.
    pub fn binding(&self, item: &Decidable, owner: &Owner) -> Binding {
        let project = match nearest(&self.project.decisions, item, owner) {
            None => ProjectSays::Undecided,
            Some((by, Decision::Project)) => ProjectSays::Project(by),
            Some((by, Decision::Personal)) => ProjectSays::Personal(by),
            Some((by, Decision::Off(reason))) => ProjectSays::Off { by, reason: reason.clone() },
        };
        Binding { project, person: PersonSays::of(&self.personal.decisions, item, owner) }
    }

    /// The accept entries.
    pub fn accepts(&self) -> Accepts<'a> {
        Accepts { entries: &self.project.accept }
    }
}

/// The accept entries of `forge.yaml`.
#[derive(Debug, Clone, Copy)]
pub struct Accepts<'a> {
    entries: &'a [Accept],
}

impl<'a> Accepts<'a> {
    /// The first entry holding the finding, if one does (07.30, 07.31); a held finding is dropped from the run
    /// (07.32).
    pub fn holding(&self, finding: &Finding) -> Option<&'a Accept> {
        self.entries.iter().find(|a| a.rule == finding.rule && holds(a, finding))
    }
}

/// The accept entry that holds one finding, as the person writes it in `forge.yaml` (11.29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptBy {
    /// `files:` its one file.
    File(String),
    /// `text:` its message: a finding about no file, or about several.
    Text(String),
}

impl AcceptBy {
    /// The entry holding `finding` ([`Accepts::holding`]).
    pub fn holding(finding: &Finding) -> AcceptBy {
        let mut paths = finding.paths();
        match paths.next() {
            Some(first) if paths.all(|p| p == first) => {
                AcceptBy::File(forge_core::glob::literal_path(first).into_owned())
            }
            _ => AcceptBy::Text(finding.message.clone()),
        }
    }
}

/// The globs of `files:` hold a finding whose every path (its location's and its related locations') they match, and never
/// one with no path (07.31); a text holds the finding whose message it equals, alone or after its `path:line` prefix.
fn holds(a: &Accept, finding: &Finding) -> bool {
    let files = |g: &forge_packs::model::values::Globs| {
        let mut paths = finding.paths().peekable();
        paths.peek().is_some() && paths.all(|p| g.is_match(p))
    };
    let text = |t: &str| {
        let t = t.trim();
        let message = finding.message.trim();
        t == message || finding.location.as_ref().is_some_and(|l| t == format!("{l} {message}"))
    };
    a.files.as_ref().is_none_or(files) && a.text.as_deref().is_none_or(text)
}

//! Decisions (spec 07): who each rule, policy, capability and setup binds, from `forge.yaml`'s `decisions` and the
//! personal file; and the `accept` entries that set single findings aside.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::PackId;
use forge_core::output::Finding;
use forge_packs::ids::Decidable;
use forge_packs::model::Owner;
use forge_packs::model::project::{Accept, Decision};
use forge_packs::{PersonalConfig, ProjectConfig};

use crate::error::DecisionError;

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
    /// The personal file does not name it.
    Silent,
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
            (ProjectSays::Personal(_) | ProjectSays::Off { .. }, PersonSays::Silent) => Audience::Nobody,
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
    /// file (`PersonalConfig::default()` when there is none, as in CI). A setup's own entry of `personal` is refused
    /// (07.19).
    pub fn new(project: &'a ProjectConfig, personal: &'a PersonalConfig) -> Result<Decisions<'a>, DecisionError> {
        for (id, decision) in &project.decisions {
            if let (Decidable::Setup(setup), Decision::Personal) = (id, decision) {
                return Err(DecisionError::PersonalSetup(setup.clone()));
            }
        }
        Ok(Decisions { project, personal })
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
        static PERSONAL: PersonalConfig = PersonalConfig { takes: BTreeSet::new(), notes: Vec::new() };
        Decisions { project: &PROJECT, personal: &PERSONAL }
    }

    /// `forge.yaml`, as read.
    pub fn project(&self) -> &'a ProjectConfig {
        self.project
    }

    /// The deciding entries an item is looked up under, nearest first: its id, then each enclosing pack (07.10).
    fn entries(item: &Decidable, owner: &Owner) -> Vec<Decidable> {
        let mut out = vec![item.clone()];
        if let Owner::Pack(pack) = owner {
            out.push(Decidable::Pack(pack.clone()));
            out.extend(pack.ancestors().map(Decidable::Pack));
        }
        out
    }

    /// Who an item binds.
    pub fn binding(&self, item: &Decidable, owner: &Owner) -> Binding {
        let entries = Self::entries(item, owner);
        let project = entries.iter().find_map(|e| self.project.decisions.get(e).map(|d| (e, d))).map_or(
            ProjectSays::Undecided,
            |(e, d)| match d {
                Decision::Project => ProjectSays::Project(e.clone()),
                Decision::Personal => ProjectSays::Personal(e.clone()),
                Decision::Off(reason) => ProjectSays::Off { by: e.clone(), reason: reason.clone() },
            },
        );
        let person =
            entries.into_iter().find(|e| self.personal.takes.contains(e)).map_or(PersonSays::Silent, PersonSays::Takes);
        Binding { project, person }
    }

    /// The accept entries.
    pub fn accepts(&self) -> Accepts<'a> {
        Accepts { entries: &self.project.accept }
    }

    /// The packs `forge.yaml` names in `packs.add`.
    pub fn added(&self) -> impl Iterator<Item = &'a PackId> {
        self.project.add.iter()
    }
}

/// The accept entries of `forge.yaml`.
#[derive(Debug, Clone, Copy)]
pub struct Accepts<'a> {
    entries: &'a [Accept],
}

impl<'a> Accepts<'a> {
    /// Every entry.
    pub fn entries(&self) -> &'a [Accept] {
        self.entries
    }

    /// The first entry holding the finding, if one does (07.30, 07.31); a held finding is dropped from the run
    /// (07.32).
    pub fn holding(&self, finding: &Finding) -> Option<&'a Accept> {
        self.entries.iter().find(|a| a.rule == finding.rule && holds(a, finding))
    }
}

/// A `file:` glob holds a finding whose every path (its location's and its related locations') it matches, and never
/// one with no path (07.31); a text holds the finding whose message it equals, alone or after its `path:line` prefix.
fn holds(a: &Accept, finding: &Finding) -> bool {
    let file = |g: &forge_packs::model::values::Globs| {
        let mut paths = finding.paths().peekable();
        paths.peek().is_some() && paths.all(|p| g.is_match(p))
    };
    let text = |t: &str| {
        let t = t.trim();
        let message = finding.message.trim();
        t == message || finding.location.as_ref().is_some_and(|l| t == format!("{l} {message}"))
    };
    a.file.as_ref().is_none_or(file) && a.text.as_deref().is_none_or(text)
}

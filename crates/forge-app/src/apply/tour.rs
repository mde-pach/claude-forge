//! Apply's tour at a terminal (10.79–10.84): the Rules stage built from the plan and its answers turned into
//! entries; the Your files stage's steps built from a round's change set and setups.

use std::collections::{BTreeMap, BTreeSet};

use forge_apply::setup::SetupProposal;
use forge_apply::{ChangeSet, Consent, Proposal};
use forge_model::{PackState, Plan, ProjectSays};
use forge_packs::ids::Decidable;

use super::DecidedEntry;
use crate::analysis::Analysis;
use crate::forge_yaml::Entry;
use crate::port::{Bind, FileStep, RulesAnswers, StepKind, TourPack, TourRule};

/// What a decision says, as the tour shows it.
fn bind(says: &ProjectSays) -> Option<Bind> {
    match says {
        ProjectSays::Undecided => None,
        ProjectSays::Project(_) => Some(Bind::Project),
        ProjectSays::Personal(_) => Some(Bind::Me),
        ProjectSays::Off { reason, .. } => Some(Bind::Off(reason.clone())),
    }
}

/// The entry deciding it, when one does.
fn by(says: &ProjectSays) -> Option<&Decidable> {
    match says {
        ProjectSays::Undecided => None,
        ProjectSays::Project(d) | ProjectSays::Personal(d) | ProjectSays::Off { by: d, .. } => Some(d),
    }
}

/// The pack of an item id; empty for the project layer's.
fn pack_of(id: &forge_core::ids::RuleId) -> String {
    id.pack().map(|p| p.to_string()).unwrap_or_default()
}

/// `pack` and every pack enclosing it.
fn with_parents(pack: &str) -> Vec<String> {
    let mut out = vec![pack.to_owned()];
    let mut at = pack;
    while let Some((parent, _)) = at.rsplit_once('/') {
        out.push(parent.to_owned());
        at = parent;
    }
    out
}

/// 10.80, 10.81: the Rules stage's packs, a parent before its children; `None` when no active rule or policy is
/// undecided or new since the last apply.
pub(super) fn rules_stage(plan: &Plan<'_, '_>, recorded: Option<&BTreeMap<String, String>>) -> Option<Vec<TourPack>> {
    let recorded = recorded.filter(|r| !r.is_empty());
    let rules = plan.rules().filter(|r| r.is_active()).map(|r| (&r.rule.id, &r.rule.description, &r.binding.project));
    let policies =
        plan.policies().filter(|p| p.is_active()).map(|p| (&p.policy.id, &p.policy.description, &p.binding.project));
    let items: Vec<_> = rules.chain(policies).collect();
    let is_new = |id: &forge_core::ids::RuleId, says: &ProjectSays| {
        recorded.is_some_and(|r| !r.contains_key(id.as_str())) && matches!(by(says), Some(Decidable::Pack(_)))
    };
    if !items.iter().any(|(id, _, says)| **says == ProjectSays::Undecided || is_new(id, says)) {
        return None;
    }
    let ids: BTreeSet<String> = items.iter().flat_map(|(id, ..)| with_parents(&pack_of(id))).collect();
    // A parent before its children: by segments.
    let mut order: Vec<String> = ids.into_iter().collect();
    order.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    let index: BTreeMap<&str, usize> = order.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
    let units = plan.facts().units();
    let states: BTreeMap<String, Vec<String>> = plan
        .activation()
        .states()
        .filter_map(|(id, state)| match state {
            PackState::Active { cause, .. } => {
                Some((id.to_string(), crate::report::sources::active_reasons(units, cause)))
            }
            PackState::Inactive(_) => None,
        })
        .collect();
    let catalog = plan.facts().catalog();
    let mut packs: Vec<TourPack> = order
        .iter()
        .map(|id| TourPack {
            id: id.clone(),
            parent: id.rsplit_once('/').and_then(|(p, _)| index.get(p).copied()),
            description: catalog
                .packs()
                .find(|p| p.id.to_string() == *id)
                .map(|p| p.description.clone())
                .unwrap_or_default(),
            why: states.get(id).cloned().unwrap_or_default(),
            answer: None,
            rules: Vec::new(),
        })
        .collect();
    for (id, description, says) in items {
        let pack = pack_of(id);
        let Some(&at) = index.get(pack.as_str()) else { continue };
        let own = match by(says) {
            Some(Decidable::Rule(_)) => bind(says),
            // The deciding pack's entry is that pack's answer.
            Some(Decidable::Pack(p)) => {
                if let Some(&deciding) = index.get(p.to_string().as_str()) {
                    packs[deciding].answer = bind(says);
                }
                None
            }
            _ => None,
        };
        packs[at].rules.push(TourRule {
            id: id.to_string(),
            description: description.clone(),
            own,
            new: is_new(id, says),
        });
    }
    Some(packs)
}

/// 10.82: the entries the answers make, each where it differs from what decided it before.
pub(super) fn entries(packs: &[TourPack], answers: &RulesAnswers) -> Vec<DecidedEntry> {
    let entry = |id: &str, b: &Bind| match b {
        Bind::Project => DecidedEntry { entry: Entry::Project(id.to_owned()), personal_too: false },
        Bind::Me => DecidedEntry { entry: Entry::Personal(id.to_owned()), personal_too: true },
        Bind::Off(reason) => DecidedEntry { entry: Entry::Off(id.to_owned(), reason.clone()), personal_too: false },
    };
    let mut out = Vec::new();
    for (i, pack) in packs.iter().enumerate() {
        if let Some(b) = answers.packs.get(i).and_then(Option::as_ref)
            && pack.answer.as_ref() != Some(b)
            && !pack.id.is_empty()
        {
            out.push(entry(&pack.id, b));
        }
        for (j, rule) in pack.rules.iter().enumerate() {
            if let Some(b) = answers.rules.get(i).and_then(|r| r.get(j)).and_then(Option::as_ref)
                && rule.own.as_ref() != Some(b)
            {
                out.push(entry(&rule.id, b));
            }
        }
    }
    out
}

/// The change of a proposal, said for the person.
fn proposal_step(p: &Proposal, path: &str, title: Option<&str>) -> FileStep {
    let (title, what) = match p {
        Proposal::GitHook => (
            "Commit check".to_owned(),
            "Your own commits are checked too, with claude-forge check --changed (git's pre-commit hook).".to_owned(),
        ),
        Proposal::Block => (
            "Commit check".to_owned(),
            format!("Your own commits are checked too, with claude-forge check --changed, in {path}."),
        ),
        Proposal::Include(setup) => {
            let tool = setup.as_str().rsplit('/').next().unwrap_or(setup.as_str());
            (
                title.map_or_else(|| format!("{tool} settings"), str::to_owned),
                format!("Forge's {tool} settings reach {tool}: its include is added to {path}."),
            )
        }
    };
    FileStep { title, what, body: vec![path.to_owned()], kind: StepKind::Proposal }
}

/// 10.83: the Your files stage's steps of this round: Forge's files needing consent, the proposals (each once), the
/// setups not answered in an earlier round. Each comes with what it stands for.
pub(super) fn file_steps(
    a: &Analysis<'_, '_, '_>,
    cs: &ChangeSet,
    pre_commit: bool,
    answered: &BTreeMap<String, bool>,
) -> Vec<(FileStep, Stands)> {
    let mut steps = Vec::new();
    let confirm: Vec<String> =
        cs.changes().iter().filter(|c| c.consent == Consent::Confirm).map(|c| c.path.to_string()).collect();
    if !confirm.is_empty() {
        steps.push((
            FileStep {
                title: "Forge's files".to_owned(),
                what: "Forge adds or changes these files, committed with your project.".to_owned(),
                body: confirm,
                kind: StepKind::Write,
            },
            Stands::Write,
        ));
    }
    let mut seen = BTreeSet::new();
    for c in cs.changes() {
        if let Consent::Proposal(p) = &c.consent
            && seen.insert(p.clone())
            && !(pre_commit && matches!(p, Proposal::GitHook | Proposal::Block))
        {
            let title = match p {
                Proposal::Include(s) => a.loaded.catalog.setup(s).map(|s| s.title.as_str()),
                _ => None,
            };
            steps.push((proposal_step(p, &c.path.to_string(), title), Stands::Proposal(p.clone())));
        }
    }
    for p in a.setups.iter().filter(|p| !answered.contains_key(&p.setup.to_string())) {
        steps.push((setup_step(p), Stands::Setup(p.setup.to_string())));
    }
    steps
}

/// A setup's step: its question, its diff and its commands.
fn setup_step(p: &SetupProposal) -> FileStep {
    FileStep {
        title: p.title.clone(),
        what: format!("{}?", p.question()),
        body: super::round::shown(p).lines().map(str::to_owned).collect(),
        kind: StepKind::Setup,
    }
}

/// What a step of the Your files stage stands for.
#[derive(Debug, Clone)]
pub(super) enum Stands {
    /// The consent to write (10.7).
    Write,
    /// A proposal (10.40, 05.72).
    Proposal(Proposal),
    /// A setup, by id (05.70).
    Setup(String),
}

//! Apply's tour at a terminal (10.79–10.84): the Rules stage built from the plan and its answers turned into
//! entries; the Your files stage's steps built from a round's change set and setups.

use std::collections::{BTreeMap, BTreeSet};

use forge_apply::setup::SetupProposal;
use forge_apply::{ChangeSet, Consent, Proposal};
use forge_core::PROGRAM;
use forge_core::ids::{PackId, RuleId};
use forge_project::model::{PackState, Plan, ProjectSays};
use forge_project::packs::ids::Decidable;

use super::DecidedEntry;
use crate::analysis::Analysis;
use crate::forge_yaml::Entry;
use crate::port::{Decision, FileStep, RulesStage, StepKind, TourPack, TourRule};
use crate::writing::setup_text;

/// What `forge.yaml` decides.
fn decided(says: &ProjectSays) -> Option<Decision> {
    match says {
        ProjectSays::Undecided => None,
        ProjectSays::Project(_) => Some(Decision::Project),
        ProjectSays::Personal(_) => Some(Decision::Personal),
        ProjectSays::Off { reason, .. } => Some(Decision::Off(reason.clone())),
    }
}

/// The entry deciding it, when one does.
fn by(says: &ProjectSays) -> Option<&Decidable> {
    match says {
        ProjectSays::Undecided => None,
        ProjectSays::Project(d) | ProjectSays::Personal(d) | ProjectSays::Off { by: d, .. } => Some(d),
    }
}

/// 10.80, 10.81: the Rules stage's packs, a parent before its children; `None` when no rule or policy is active.
pub(super) fn rules_stage(plan: &Plan<'_, '_>, recorded: Option<&BTreeMap<String, String>>) -> Option<RulesStage> {
    let recorded = recorded.filter(|r| !r.is_empty());
    let rules = plan.rules().filter(|r| r.is_active()).map(|r| (&r.rule.id, &r.rule.description, &r.binding.project));
    let policies = plan
        .policies()
        .filter(|p| p.is_active())
        .map(|p| (&p.policy.id, &p.policy.judges.description, &p.binding.project));
    let items: Vec<_> = rules.chain(policies).collect();
    let is_new = |id: &RuleId, says: &ProjectSays| {
        recorded.is_some_and(|r| !r.contains_key(id.as_str())) && matches!(by(says), Some(Decidable::Pack(_)))
    };
    if items.is_empty() {
        return None;
    }
    // `None`: the project layer's items. A parent before its children: by segments.
    let mut order: Vec<Option<PackId>> = items
        .iter()
        .flat_map(|(id, ..)| match id.pack() {
            Some(p) => p.ancestors().chain([p.clone()]).map(Some).collect(),
            None => vec![None],
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let segments = |p: &Option<PackId>| -> Vec<String> {
        p.iter().flat_map(|p| p.as_str().split('/').map(str::to_owned).collect::<Vec<_>>()).collect()
    };
    order.sort_by_key(segments);
    let index: BTreeMap<Option<PackId>, usize> = order.iter().cloned().enumerate().map(|(i, p)| (p, i)).collect();
    let units = plan.facts().units();
    let states: BTreeMap<&PackId, Vec<String>> = plan
        .activation()
        .states()
        .filter_map(|(id, state)| match state {
            PackState::Active { cause, .. } => Some((id, crate::report::sources::active_reasons(units, cause))),
            PackState::Inactive(_) => None,
        })
        .collect();
    let catalog = plan.facts().catalog();
    let mut packs: Vec<TourPack> = order
        .iter()
        .map(|id| TourPack {
            id: id.as_ref().map(ToString::to_string).unwrap_or_default(),
            parent: id.as_ref().and_then(PackId::parent).and_then(|p| index.get(&Some(p)).copied()),
            description: id.as_ref().and_then(|id| catalog.pack(id)).map(|p| p.description.clone()).unwrap_or_default(),
            why: id.as_ref().and_then(|id| states.get(id)).cloned().unwrap_or_default(),
            decided: None,
            rules: Vec::new(),
        })
        .collect();
    for (id, description, says) in items {
        let own = match by(says) {
            Some(Decidable::Rule(_)) => decided(says),
            // The deciding pack's entry is that pack's decision.
            Some(Decidable::Pack(p)) => {
                if let Some(&deciding) = index.get(&Some(p.clone())) {
                    packs[deciding].decided = decided(says);
                }
                None
            }
            _ => None,
        };
        packs[index[&id.pack()]].rules.push(TourRule {
            id: id.to_string(),
            description: description.clone(),
            decided: own,
            new: is_new(id, says),
        });
    }
    Some(RulesStage::new(packs))
}

/// 10.82: the entries the answers make, each where it differs from what decided it before.
pub(super) fn entries(stage: &RulesStage) -> Vec<DecidedEntry> {
    let entry = |(id, says): (&str, &Decision)| DecidedEntry {
        entry: Entry { id: id.to_owned(), says: says.clone() },
        personal_too: *says == Decision::Personal,
    };
    stage.changed().map(entry).collect()
}

/// The change of a proposal, said for the person.
fn proposal_step(p: &Proposal, path: &str, title: Option<&str>) -> FileStep {
    let (title, what) = match p {
        Proposal::GitHook => (
            "Commit check".to_owned(),
            format!("Your own commits are checked too, with {PROGRAM} check --changed (git's pre-commit hook)."),
        ),
        Proposal::Block => (
            "Commit check".to_owned(),
            format!("Your own commits are checked too, with {PROGRAM} check --changed, in {path}."),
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
                Proposal::Include(s) => a.plan.facts().catalog().setup(s).map(|s| s.title.as_str()),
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
        body: setup_text(p).lines().map(str::to_owned).collect(),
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

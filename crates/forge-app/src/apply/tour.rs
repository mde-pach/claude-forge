//! Apply's tour at a terminal (10.79–10.84): the Rules stage built from the plan and its answers turned into
//! entries; the Your files stage's steps built from a round's change set and setups.

use std::collections::{BTreeMap, BTreeSet};

use forge_apply::setup::SetupProposal;
use forge_apply::{ArtifactPath, Proposal};
use forge_core::ids::{PackId, RuleId, SetupId};
use forge_core::{CHECK_CHANGED, PROGRAM};
use forge_project::model::{Decisions, PackState, PersonSays, Plan, ProjectSays};
use forge_project::packs::Catalog;
use forge_project::packs::ids::Decidable;
use forge_project::packs::model::Owner;
use forge_project::packs::model::project::PersonalDecision;

use super::Decided;
use super::totals::{Answers, shown};
use crate::analysis::Analysis;
use crate::forge_yaml::Entry;
use crate::port::{Decision, FileStep, RulesStage, StepKind, TourPack, TourRule};
use crate::writing::{setup_text, unconfirmed};

/// The entry deciding it, when one does.
fn by(says: &ProjectSays) -> Option<&Decidable> {
    match says {
        ProjectSays::Undecided => None,
        ProjectSays::Project(d) | ProjectSays::Personal(d) | ProjectSays::Off { by: d, .. } => Some(d),
    }
}

/// 10.80, 10.81: the Rules stage's packs, a parent before its children; `None` when no rule or policy is active.
pub(super) fn rules_stage(
    plan: &Plan<'_, '_>,
    decisions: &Decisions<'_>,
    recorded: Option<&BTreeMap<String, String>>,
) -> Option<RulesStage> {
    let decided = |id: Decidable| decisions.project().decisions.get(&id).cloned();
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
            decided: id.clone().and_then(|id| decided(Decidable::Pack(id))),
            rules: Vec::new(),
        })
        .collect();
    for (id, description, says) in items {
        packs[index[&id.pack()]].rules.push(TourRule {
            id: id.to_string(),
            description: description.clone(),
            decided: decided(Decidable::Rule(id.clone())),
            new: is_new(id, says),
        });
    }
    Some(RulesStage::new(packs))
}

/// 10.82: the entries the answers make, each where it differs from what decided it before; and in this person's own
/// file what `Me` takes, and what `Off` leaves: its entry goes, and where an enclosing pack's would still take it, it is
/// off there too.
pub(super) fn answers(stage: &RulesStage, decisions: &Decisions<'_>, catalog: &Catalog) -> Decided {
    let entries: Vec<Entry> =
        stage.changed().map(|(id, says)| Entry { id: id.to_owned(), says: says.clone() }).collect();
    let decidable = |id: &str| catalog.decidable(id).ok().flatten();
    let before = &decisions.personal().decisions;
    let mut after = before.clone();
    let mut personal: Vec<Entry> = entries.iter().filter(|e| e.says == Decision::Personal).cloned().collect();
    after.extend(personal.iter().filter_map(|e| Some((decidable(&e.id)?, PersonalDecision::Personal))));
    let mut untaken = Vec::new();
    for (id, reason, turned) in stage.off() {
        let Some(item) = decidable(&id) else { continue };
        let pack = match &item {
            Decidable::Pack(p) => Some(p.clone()),
            item => PackId::parse(item.as_str()).ok().and_then(|p| p.parent()),
        };
        let owner = pack.map_or(Owner::Project, Owner::Pack);
        let takes = |file: &BTreeMap<_, _>| matches!(PersonSays::of(file, &item, &owner), PersonSays::Takes(_));
        // off already, and taken all the same: decided so in both files (07.21)
        if !turned && takes(before) {
            continue;
        }
        let own = after.get(&item) == Some(&PersonalDecision::Personal);
        if own {
            after.remove(&item);
        }
        if takes(&after) {
            personal.push(Entry { id, says: Decision::Off(reason.clone()) });
            after.insert(item, PersonalDecision::Off(reason));
        } else if own {
            untaken.push(id);
        }
    }
    Decided { entries, personal, untaken }
}

/// A proposal's step: what it does, and every file it changes.
fn proposal_step(p: &Proposal, files: &[ArtifactPath], title: Option<&str>) -> FileStep {
    let body: Vec<String> = files.iter().map(ToString::to_string).collect();
    let (title, what) = match p {
        Proposal::GitHook => (
            "Commit check".to_owned(),
            format!("Your own commits are checked too, with {PROGRAM} {CHECK_CHANGED} (git's pre-commit hook)."),
        ),
        Proposal::Block => (
            "Commit check".to_owned(),
            format!("Your own commits are checked too, with {PROGRAM} {CHECK_CHANGED}, in {}.", body.join(", ")),
        ),
        Proposal::Include(setup) => {
            let tool = setup.as_str().rsplit('/').next().unwrap_or(setup.as_str());
            (
                title.map_or_else(|| format!("{tool} settings"), str::to_owned),
                format!("Forge's {tool} settings reach {tool}: its include is added to {}.", body.join(", ")),
            )
        }
    };
    FileStep { title, what, body, kind: StepKind::Proposal }
}

/// 10.83: the Your files stage's steps of this round: Forge's files needing consent, the proposals and the setups, for
/// what no answer covers yet. Each comes with what it asks for.
pub(super) fn file_steps(a: &Analysis<'_, '_, '_>, answers: &Answers) -> Vec<(FileStep, Asks)> {
    let cs = &a.prepared.changes;
    let mut steps = Vec::new();
    let files = unconfirmed(cs, &answers.confirmed);
    if !files.is_empty() {
        let step = FileStep {
            title: "Forge's files".to_owned(),
            what: "Forge adds or changes these files, committed with your project.".to_owned(),
            body: files.iter().map(ToString::to_string).collect(),
            kind: StepKind::Write,
        };
        steps.push((step, Asks::Write(files)));
    }
    for (p, mut files) in cs.proposals() {
        files.retain(|file| answers.proposal(&p, file).is_none());
        if files.is_empty() {
            continue;
        }
        let title = match &p {
            Proposal::Include(s) => a.plan.facts().catalog().setup(s).map(|s| s.title.as_str()),
            _ => None,
        };
        steps.push((proposal_step(&p, &files, title), Asks::Proposal(p, files)));
    }
    for p in a.setups.iter().filter(|p| answers.setup(p).is_none()) {
        steps.push((setup_step(p), Asks::Setup(p.setup.clone(), shown(p))));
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

/// What a step of the Your files stage asks for.
#[derive(Debug, Clone)]
pub(super) enum Asks {
    /// The consent to write these files (10.7).
    Write(Vec<ArtifactPath>),
    /// A proposal, for these files (10.40, 05.72).
    Proposal(Proposal, Vec<ArtifactPath>),
    /// A setup, with what it shows (05.70).
    Setup(SetupId, BTreeSet<String>),
}

//! The setup edits of 04.54, made before a run asserts, and the run itself.

use forge_apply::setup::{ActionWritten, action_file, write_action};
use forge_model::{Plan, ProjectFacts};
use forge_packs::Catalog;
use forge_packs::ids::ActionId;
use forge_packs::model::items::Setup;

use super::Live;
use super::checks::{self, Asked, RunAsk};
use crate::hook::decide::TurnView;
use crate::hook::error::HookError;
use crate::hook::turn::{RunSummary, TurnBase};

/// Each setup action a `keys` enforcement in effect names (`setup`), with the unit it is in effect in, once.
fn named_actions<'c>(
    plan: &'c Plan<'c, 'c>,
    facts: &ProjectFacts<'_>,
    catalog: &'c Catalog,
) -> Vec<(&'c Setup, &'c ActionId, String)> {
    let mut wanted: Vec<(&Setup, &ActionId, String)> = Vec::new();
    for rule in plan.rules() {
        for here in &rule.units {
            let dir = facts.units().get(here.unit).dir();
            let named = (here.enforcements.iter().filter(|e| e.in_effect()))
                .filter_map(|e| e.enforcement.keys()?.setup.as_ref())
                .filter_map(|(setup, action)| Some((catalog.setup(setup)?, action)));
            for (setup, action) in named {
                if !wanted.iter().any(|(s, a, d)| s.id == setup.id && *a == action && d == dir) {
                    wanted.push((setup, action, dir.to_owned()));
                }
            }
        }
    }
    wanted
}

impl Live<'_> {
    pub(super) fn run(&self, asked: Asked<'_>, turn: TurnView<'_>) -> Result<RunSummary, HookError> {
        let store = &self.planning.scope.store;
        let written = match asked {
            Asked::AfterEdit(files) => self.setup_edits(Some(files), turn.base)?,
            Asked::TurnEnd => self.setup_edits(None, turn.base)?,
            Asked::Outside(_) => Vec::new(),
        };
        let mut summary = checks::run(
            self.planning,
            &RunAsk { asked, turn, bases: &store.bases_dir(), mirror: &store.mirror_dir() },
        )?;
        for w in written.iter().rev() {
            let advice = w.advice();
            summary.by_file.entry(w.file.clone()).or_default().insert(0, advice.clone());
            summary.text = if summary.text.is_empty() { advice } else { format!("{advice}\n{}", summary.text) };
        }
        Ok(summary)
    }

    /// The setup edits of 04.54, made before a run asserts: each file of a setup action a `keys` enforcement in
    /// effect names (`setup`) that the change created (absent at the turn's base, present now; with `only`, one of
    /// those files) gets that action's edit, written by forge-apply's one writer.
    fn setup_edits(&self, only: Option<&[String]>, base: Option<&TurnBase>) -> Result<Vec<ActionWritten>, HookError> {
        let project = self.project()?;
        let wanted = named_actions(self.planning.plan()?, self.planning.facts()?, self.planning.catalog()?);
        let world = self.planning.world;
        let (false, Some(claude)) = (wanted.is_empty(), world.env.claude_config_dir()) else {
            return Ok(Vec::new());
        };
        let bases = forge_apply::Bases::project(project.root.clone(), claude, world.home.machine_record(&project.repo));
        let mut out = Vec::new();
        for (setup, action, dir) in wanted {
            let Some(file) = action_file(setup, action, &dir) else {
                continue;
            };
            let created = only.is_none_or(|files| files.contains(&file))
                && project.root.join(&file).is_file()
                && self.base_text(&file, base)?.is_none();
            if created {
                out.extend(
                    write_action(setup, action, &dir, &bases).map_err(|e| HookError::Plan(format!("{file}: {e}")))?,
                );
            }
        }
        Ok(out)
    }
}

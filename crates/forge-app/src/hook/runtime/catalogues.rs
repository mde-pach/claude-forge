//! The catalogues given after an edit (05.101–05.104): for each active catalogue not given this turn, the first
//! edited file of its scope that adds an entry, with the entries already in reach of it.

use std::collections::BTreeSet;

use forge_check::catalogue::dir_of;
use forge_core::output::{Note, NoteKind};

use super::Live;
use crate::catalogue::{Here, active, given_text};
use crate::hook::decide::CatalogueAnswer;
use crate::hook::error::HookError;
use crate::hook::turn::TurnBase;

impl Live<'_> {
    pub(super) fn catalogues_after(
        &self,
        files: &[String],
        base: Option<&TurnBase>,
        given: &BTreeSet<String>,
    ) -> Result<CatalogueAnswer, HookError> {
        let plan = self.planning.plan()?;
        let facts = self.planning.facts()?;
        let root = &self.project()?.root;
        let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
        let mut answer = CatalogueAnswer::default();
        for cat in active(plan).iter().filter(|c| !given.contains(c.catalogue.id.as_str())) {
            let in_units = Here::active_in(plan, cat.catalogue);
            let here = Here { facts, active: &in_units };
            for file in files.iter().filter(|f| here.holds(cat.catalogue, f)) {
                let give = || -> Result<Option<String>, String> {
                    let now = read(file).ok_or_else(|| format!("{file} could not be read"))?;
                    let before = self.base_text(file, base).map_err(|e| e.to_string())?;
                    let before = before.map(|b| String::from_utf8_lossy(&b).into_owned());
                    let added = here.added(cat.catalogue, file, (&now, before.as_deref()))?;
                    if added.is_empty() {
                        return Ok(None);
                    }
                    let listing = here.listing(cat.catalogue, dir_of(file), std::slice::from_ref(file), &read)?;
                    Ok(given_text(cat, file, &added, &listing, self.budgets.catalogue_lines))
                };
                match give() {
                    Ok(Some(text)) => {
                        answer.texts.push(text);
                        answer.given.push(cat.catalogue.id.to_string());
                        break;
                    }
                    Ok(None) => {}
                    Err(why) => answer.notes.push(Note::new(
                        NoteKind::Machine,
                        format!("The catalogue {} could not be read after an edit: {why}", cat.catalogue.id),
                    )),
                }
            }
        }
        Ok(answer)
    }
}

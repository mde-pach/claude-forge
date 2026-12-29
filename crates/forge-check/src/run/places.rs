//! Where a job runs for a unit (08.72): there, or in each project its operation runs in.

use std::collections::BTreeSet;

use forge_core::relpath::{deepest, seen_from, within};
use forge_packs::model::items::Runs;
use forge_packs::model::support::InEach;

use super::Check;
use super::jobs::UnitJobs;
use crate::exec::{Done, Places, ProjectPlace};
use crate::host::{Held, dependencies};
use crate::outcome::{RuleRun, Skip};

impl<'c> Check<'_, '_, 'c> {
    /// Where something runs for a unit (08.72): what runs in each project, in those the unit holds, or the one it is in; on
    /// a change, only in those of the files that make it due (`touched`: all of them, and those it says when none has a
    /// project). With none it is not due there.
    pub(super) fn places(
        &self,
        unit: &UnitJobs<'_, 'c>,
        runs: &Runs,
        touched: Option<(&[String], &[&String])>,
    ) -> (Places, Option<Done>) {
        let Some(InEach::Holding(manifest)) = runs.in_each(self.catalog()) else {
            return (Places::unit(), None);
        };
        let units = self.facts().units();
        let all = self.facts().projects(manifest);
        let of = |path: &str| deepest(&all, path);
        let own = of(&unit.data.dir);
        let here = |p: &&String| units.of_path(p) == unit.ru.unit || Some(*p) == own;
        let dirs: BTreeSet<&String> = match touched {
            Some((files, _)) => files.iter().filter_map(|f| of(f)).filter(here).collect(),
            None => all.iter().filter(here).collect(),
        };
        let place = |p: &&String| {
            let holds = units.of_path(p);
            let mut data = if holds == unit.ru.unit {
                unit.data.clone()
            } else {
                // the project the unit is in: what the rule reads is still of the unit
                let dir = units.get(holds).dir();
                let seen =
                    |files: &Vec<String>| files.iter().map(|f| seen_from(dir, &unit.data.repo_path(f))).collect();
                let roles = unit.data.roles.iter().map(|(role, files)| (role.clone(), seen(files))).collect();
                Held { facts: unit.data.facts.clone(), roles, ..Held::at(dir) }
            };
            data.dependencies = dependencies(self.plan, holds);
            let sub = within(&data.dir, p).unwrap_or_default().to_owned();
            ProjectPlace { unit: data, sub }
        };
        let places: Vec<ProjectPlace> = dirs.iter().map(place).collect();
        let homeless = touched.and_then(|(_, there)| there.iter().find(|f| of(f).is_none()));
        let done = places.is_empty().then(|| match homeless {
            Some(file) => Done::skipped(Skip::NothingToRead(format!("no {manifest} is above {file}"))),
            None => Done::of(RuleRun::NotDue),
        });
        (Places::Projects(places), done)
    }
}

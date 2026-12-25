//! What a job of a unit is handed: what pack code holds of it ([`Held`]), when its rule reads it.

use std::collections::{BTreeMap, BTreeSet};

use forge_model::{Judge, UnitId};
use forge_packs::model::items::{Action, Enforcement, Rule};
use forge_packs::model::shell::ShellHole;

use super::Check;
use crate::exec::UnitData;
use crate::host::{Held, dependencies};

impl<'c> Check<'_, '_, 'c> {
    /// What the job of a unit is handed: what it holds and its roles when the rule reads them, else its directory.
    /// `held`: what each unit asked so far holds, but for a rule's roles.
    pub(super) fn unit_data(
        &self,
        (held, judge): (&mut BTreeMap<UnitId, Held>, &Judge<'_, 'c>),
        rule: &Rule,
        unit: UnitId,
    ) -> UnitData {
        if needs_unit_data(rule) {
            let held = held.entry(unit).or_insert_with(|| Held::of(self.plan, unit, judge)).clone();
            let names = self.roles_of(rule);
            return UnitData {
                held: held.with_roles(self.plan, unit, &names),
                unnamed: self.unnamed(names),
                project: self.project_units(unit),
            };
        }
        let mut data = UnitData::at(self.facts().units().get(unit).dir());
        // A tool run drops the unresolved imports of declared dependencies (08.45).
        if rule.actions().any(|a| matches!(a, Action::Tool { .. })) {
            data.held.dependencies = dependencies(self.plan, unit);
        }
        data
    }

    /// The directories of the units of `unit`'s project (spec 03 "Project root"): its project root and that root's
    /// workspace members, repository-relative.
    fn project_units(&self, unit: UnitId) -> Vec<String> {
        let units = self.facts().units();
        let root = units.get(unit).project_root();
        units.all().iter().filter(|u| u.project_root() == root).map(|u| u.dir().to_owned()).collect()
    }

    /// The roles a rule's actions name: `{role:x}` placeholders, extensions' declared roles, every role for an
    /// enforcement reading them.
    fn roles_of(&self, rule: &Rule) -> BTreeSet<String> {
        let every = || self.facts().roles().all().map(|r| r.name().as_str().to_owned());
        let mut names: BTreeSet<String> = BTreeSet::new();
        rule.actions().for_each(|a| match a {
            Action::Shell(script) => names.extend(script.text.holes().filter_map(|h| match h {
                ShellHole::Role(name) => Some(name.as_str().to_owned()),
                _ => None,
            })),
            Action::Extension { code, .. } => {
                let entry = self.catalog().code_entry(forge_packs::CodeKind::Check, code.name());
                names.extend(entry.into_iter().flat_map(|e| &e.roles).map(|r| r.as_str().to_owned()));
            }
            Action::Function { .. } | Action::Tool { .. } => {}
        });
        if rule.enforce.iter().any(Enforcement::reads_roles) {
            names.extend(every());
        }
        names
    }

    /// Those of `names` whose patterns name nothing (04.58).
    fn unnamed(&self, mut names: BTreeSet<String>) -> BTreeSet<String> {
        let nothing =
            |n: &String| self.facts().roles().all().any(|r| r.name().as_str() == n && r.patterns().is_empty());
        names.retain(nothing);
        names
    }
}

/// Whether the rule's actions, `settings` or `files` enforcements read the unit's roles, facts and listing.
fn needs_unit_data(rule: &Rule) -> bool {
    rule.actions().any(|a| !matches!(a, Action::Tool { .. })) || rule.enforce.iter().any(Enforcement::reads_unit_data)
}

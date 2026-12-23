//! What a job of a unit is handed: what pack code holds of it ([`Held`]), when its rule reads it.

use std::collections::{BTreeMap, BTreeSet};

use forge_model::UnitId;
use forge_packs::ids::PackId;
use forge_packs::model::Owner;
use forge_packs::model::items::{Action, Enforcement, Rule};

use super::Check;
use crate::exec::UnitData;
use crate::host::{Held, dependencies};

impl Check<'_, '_, '_> {
    /// What the job of a unit is handed: what it holds and its roles when the rule reads them, else its directory.
    /// `held`: what each unit asked so far holds, but for a rule's roles and settings.
    pub(super) fn unit_data(&self, held: &mut BTreeMap<UnitId, Held>, rule: &Rule, unit: UnitId) -> UnitData {
        if needs_unit_data(rule) {
            let held = held.entry(unit).or_insert_with(|| Held::of(self.plan, unit)).clone();
            let names = self.roles_of(rule);
            return UnitData {
                held: held
                    .with_roles(self.plan, unit, &names)
                    .with_settings(pack_of(rule).and_then(|p| self.settings.get(p))),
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

    /// The roles a rule's actions name: `{role:x}` placeholders, extensions' declared roles, every role for a function
    /// and an enforcement reading them.
    fn roles_of(&self, rule: &Rule) -> BTreeSet<String> {
        let every = || self.facts().roles().all().map(|r| r.name().as_str().to_owned());
        let mut names: BTreeSet<String> = BTreeSet::new();
        rule.actions().for_each(|a| match a {
            Action::Shell { script, .. } => names.extend(shell_roles(script).map(str::to_owned)),
            Action::Extension { code, .. } => {
                let entry = self.catalog().code_entry(forge_packs::CodeKind::Check, code.name());
                names.extend(entry.into_iter().flat_map(|e| &e.roles).map(|r| r.as_str().to_owned()));
            }
            Action::Function { .. } => names.extend(every()),
            Action::Tool { .. } => {}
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

/// The rule's pack, when an active pack owns it.
fn pack_of(rule: &Rule) -> Option<&PackId> {
    match &rule.provenance.owner {
        Owner::Pack(p) => Some(p),
        Owner::Project => None,
    }
}

/// The `{role:x}` placeholders of a shell script.
fn shell_roles(script: &str) -> impl Iterator<Item = &str> {
    script.split("{role:").skip(1).filter_map(|s| s.split_once('}').map(|(r, _)| r))
}

/// Whether the rule's actions, `keys` or `files` enforcements read the unit's roles, facts and listing.
fn needs_unit_data(rule: &Rule) -> bool {
    rule.actions().any(|a| !matches!(a, Action::Tool { .. })) || rule.enforce.iter().any(Enforcement::reads_unit_data)
}

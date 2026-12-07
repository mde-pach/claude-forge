//! What a job of a unit is handed: its listing, facts, roles, settings and dependencies, when its rule reads them.

use std::collections::{BTreeMap, BTreeSet};

use forge_model::{FactValue, UnitId};
use forge_packs::ids::PackId;
use forge_packs::model::Owner;
use forge_packs::model::items::{Action, Enforcement, Rule};
use forge_packs::model::support::RoleMarker;

use super::Check;
use crate::exec::UnitData;

impl Check<'_, '_, '_> {
    /// What the job of a unit is handed: its listing, facts and roles when the rule reads them, else its directory.
    pub(super) fn unit_data(
        &self,
        listings: &mut BTreeMap<UnitId, (Vec<String>, BTreeMap<String, String>)>,
        rule: &Rule,
        unit: UnitId,
    ) -> UnitData {
        let dir = self.facts().units().get(unit).dir().to_owned();
        let mut data = if needs_unit_data(rule) {
            let (listing, facts) = listings.entry(unit).or_insert_with(|| self.unit_listing(unit));
            let (roles, unnamed) = self.roles_for(rule, unit);
            UnitData {
                unnamed,
                dir,
                listing: listing.clone(),
                project: self.project_units(unit),
                facts: facts.clone(),
                roles,
                settings: pack_of(rule).and_then(|p| self.settings.get(p)).cloned(),
                dependencies: BTreeMap::new(),
                active_rules: Vec::new(),
            }
        } else {
            UnitData { dir, ..UnitData::default() }
        };
        // A tool run drops the unresolved imports of declared dependencies (08.45); an extension reads them.
        if rule.actions().any(|a| matches!(a, Action::Tool { .. } | Action::Extension { .. })) {
            data.dependencies = self.dependencies(unit);
        }
        data
    }

    /// The unit's declared dependencies: normalised name → version, by ecosystem.
    pub(super) fn dependencies(&self, unit: UnitId) -> BTreeMap<String, BTreeMap<String, String>> {
        self.facts()
            .deps(unit)
            .all()
            .map(|(eco, deps)| {
                (eco.as_str().to_owned(), deps.iter().map(|(n, d)| (n.clone(), d.version.to_string())).collect())
            })
            .collect()
    }

    /// The directories of the units of `unit`'s project (spec 03 "Project root"): its project root and that root's
    /// workspace members, repository-relative.
    fn project_units(&self, unit: UnitId) -> Vec<String> {
        let units = self.facts().units();
        let root = units.get(unit).project_root();
        units.all().iter().filter(|u| u.project_root() == root).map(|u| u.dir().to_owned()).collect()
    }

    /// The unit's files (unit-relative, excluded ones left out) and its known facts.
    fn unit_listing(&self, unit: UnitId) -> (Vec<String>, BTreeMap<String, String>) {
        let facts = self.facts();
        let u = facts.units().get(unit);
        let listing =
            u.files().iter().filter(|f| !facts.is_marked(RoleMarker::Excluded, &u.path_of(f))).cloned().collect();
        let known = facts
            .facts_of(unit)
            .into_iter()
            .filter_map(|(name, v)| match v {
                FactValue::Known { value, .. } => Some((name.as_str().to_owned(), value)),
                _ => None,
            })
            .collect();
        (listing, known)
    }

    /// The roles a rule's actions name (`{role:x}` placeholders, extensions' declared roles), with their files in
    /// the unit, repository-relative; and those of them whose patterns name nothing (04.58).
    fn roles_for(&self, rule: &Rule, unit: UnitId) -> (BTreeMap<String, Vec<String>>, BTreeSet<String>) {
        let facts = self.facts();
        let mut names: BTreeSet<String> = BTreeSet::new();
        let mut add = |a: &Action| match a {
            Action::Shell { script, .. } => names.extend(shell_roles(script).map(str::to_owned)),
            Action::Extension { code, .. } => {
                if let Some(entry) = self.catalog().code_entry(forge_packs::CodeKind::Check, code.name()) {
                    names.extend(entry.roles.iter().map(|r| r.as_str().to_owned()));
                }
            }
            Action::Function { .. } => names.extend(facts.roles().all().map(|r| r.name().as_str().to_owned())),
            Action::Tool { .. } => {}
        };
        rule.actions().for_each(&mut add);
        let every_role = rule.enforce.iter().any(Enforcement::reads_roles);
        if every_role {
            names.extend(facts.roles().all().map(|r| r.name().as_str().to_owned()));
        }
        let u = facts.units().get(unit);
        let unnamed = names
            .iter()
            .filter(|n| facts.roles().all().any(|r| r.name().as_str() == n.as_str() && r.patterns().is_empty()))
            .cloned()
            .collect();
        let files = names
            .into_iter()
            .filter_map(|n| {
                let role = facts.roles().all().find(|r| r.name().as_str() == n)?;
                let files = u
                    .files()
                    .iter()
                    .map(|f| u.path_of(f))
                    .filter(|p| role.matches(facts.files(), facts.units(), p))
                    .collect();
                Some((n, files))
            })
            .collect();
        (files, unnamed)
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

//! What a rule case's project holds besides the case: its `forge.yaml`, the type service's test project, and the
//! ecosystems its tools read.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::ToolId;
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::condition::Atom;
use forge_project::packs::model::items::{Enforcement, Rule, type_tools};
use forge_project::packs::model::support::Source;
use forge_sdk::ecosystem::TestPackage;
use serde_json::{Value, json};

use forge_project::PROJECT_FILE;

use super::RuleCases;
use crate::forge_yaml::Entry;
use crate::port::Decision;

/// The case project's `forge.yaml`: the case's own (when it has one), with the rule's pack and the packs its
/// conditions name outside a `not` added (04.84) and the rule decided `project`.
pub(super) fn case_config(rule: &Rule, own: Option<&str>) -> Result<String, String> {
    let mut config = match own {
        Some(text) => forge_core::yaml::parse_strict(text).map_err(|e| format!("{PROJECT_FILE}: {e}"))?,
        None => json!({}),
    };
    let obj = config.as_object_mut().ok_or_else(|| format!("{PROJECT_FILE}: not a mapping"))?;
    let conditions = std::iter::once(&rule.when).chain(rule.enforce.iter().filter_map(|e| e.when()));
    let named = conditions.flat_map(|w| w.affirmed_atoms()).filter_map(|a| match a {
        Atom::Packs(named) => Some(named.iter().map(ToString::to_string)),
        _ => None,
    });
    let packs: Vec<String> = rule.id.pack().map(|p| p.to_string()).into_iter().chain(named.flatten()).collect();
    let section = obj.entry("packs").or_insert_with(|| json!({}));
    let section = section.as_object_mut().ok_or_else(|| format!("{PROJECT_FILE}: packs is not a mapping"))?;
    let add = section.entry("add").or_insert_with(|| json!([]));
    let list = add.as_array_mut().ok_or_else(|| format!("{PROJECT_FILE}: packs.add is not a list"))?;
    for p in packs {
        if !list.iter().any(|v| v.as_str() == Some(&p)) {
            list.push(Value::String(p));
        }
    }
    // Block YAML, each value as JSON (which is YAML) and the decisions an entry a line, so that the one writer of
    // decisions adds the rule's (10.82). A decision's id is `[a-z][a-z0-9-]*` segments (02.6): always a plain scalar,
    // never quoted.
    let held = obj.remove("decisions");
    let mut text: String =
        obj.iter().map(|(key, value)| format!("{}: {value}\n", Value::String(key.clone()))).collect();
    match held {
        Some(Value::Object(decisions)) => {
            text.push_str("decisions:\n");
            text.extend(decisions.iter().map(|(id, value)| format!("  {id}: {value}\n")));
        }
        // 07.2: an empty value is read as absent
        Some(Value::Null) | None => {}
        Some(other) => text.push_str(&format!("decisions: {other}\n")),
    }
    crate::forge_yaml::record(Some(&text), &[Entry { id: rule.id.to_string(), says: Decision::Project }])
        .ok_or_else(|| format!("{PROJECT_FILE}: its decisions cannot be edited in place"))
}

impl RuleCases<'_> {
    /// The ecosystems whose packages a case's tools or type service read: a tool the project's
    /// environment can give is looked for in every environment, so it reads every declared ecosystem; the type
    /// service reads its own. Only these are installed.
    pub(super) fn read_ecosystems(
        &self,
        rule: &Rule,
        typed: Option<&EcosystemId>,
        declared: &[(EcosystemId, TestPackage)],
    ) -> BTreeSet<EcosystemId> {
        let mut out: BTreeSet<EcosystemId> = typed.into_iter().cloned().collect();
        let from_project = |id: &ToolId| self.catalog.tool(id).is_some_and(|t| t.sources.contains(&Source::Project));
        if rule.tools_run().any(from_project) {
            out.extend(declared.iter().map(|(e, _)| e.clone()));
        }
        out
    }

    /// A rule that needs a type service (its language's, or a served operation's tool's: 06.126, 06.155) runs in the
    /// project its tool's `language_server.tests` describes (06 Formats): its `deps` join the case's packages, and each
    /// of its `files` the case does not write is written in the head. The ecosystem of its language's packages, when the
    /// rule needs one.
    pub(super) fn type_project(
        &self,
        rule: &Rule,
        packages: &mut Vec<(EcosystemId, TestPackage)>,
        head: &mut BTreeMap<String, String>,
        files: &BTreeMap<String, String>,
    ) -> Option<EcosystemId> {
        let language = rule.scope.language.as_ref().and_then(|l| self.catalog.ecosystems().languages.get(l));
        let enforcements: Vec<&Enforcement> = rule.enforce.iter().collect();
        let serves = type_tools(language, &enforcements, self.catalog)
            .into_iter()
            .find_map(|tool| self.catalog.tool(tool)?.language_server.as_ref())?;
        for package in serves.tests.iter().flat_map(|t| &t.deps) {
            // at one version (checked at load)
            let Some(version) = package.version() else { continue };
            if !packages.iter().any(|(e, p)| *e == package.ecosystem && p.name == package.name) {
                let test = TestPackage { name: package.name.clone(), version: version.to_string() };
                packages.push((package.ecosystem.clone(), test));
            }
        }
        for (path, text) in serves.tests.iter().flat_map(|t| &t.files) {
            if !head.contains_key(path) && !files.contains_key(path) {
                head.insert(path.clone(), text.clone());
            }
        }
        language.and_then(|l| l.ecosystem.clone())
    }
}

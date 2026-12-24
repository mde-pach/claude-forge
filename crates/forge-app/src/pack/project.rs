//! What a rule case's project holds besides the case: its `forge.yaml`, the type service's test project, and the
//! ecosystems its tools read.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::ToolId;
use forge_core::json_template::Given;
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::condition::Atom;
use forge_project::packs::model::items::{Enforcement, Rule, type_tools};
use forge_project::packs::model::support::SourceSpec;
use forge_project::packs::model::tool_serve::{RequirementHole, TestFile, TestFileHole};
use forge_sdk::ecosystem::TestPackage;
use serde_json::{Value, json};

use forge_project::PROJECT_FILE;

use super::RuleCases;
use crate::forge_yaml::Entry;
use crate::port::Decision;
use crate::status::pretty;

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
        let from_project = |id: &ToolId| {
            self.catalog.tool(id).is_some_and(|t| t.sources.iter().any(|s| matches!(s, SourceSpec::Project { .. })))
        };
        if rule.tools_run().any(from_project) {
            out.extend(declared.iter().map(|(e, _)| e.clone()));
        }
        out
    }

    /// A rule that needs a type service (its language's, or a served operation's tool's: 06.126, 06.155) runs in the
    /// project its type-service tool's `serve.types.tests` describes (06 Formats): its `defaults` join the case's
    /// packages (of `package.ecosystem`), and each of its `files` the case does not write is written in the head,
    /// `{dependencies}`, `{types}` and `{requirements}` filled from those packages. The type service's ecosystem,
    /// when the rule needs one.
    pub(super) fn type_project(
        &self,
        rule: &Rule,
        packages: &mut Vec<(EcosystemId, TestPackage)>,
        head: &mut BTreeMap<String, String>,
        files: &BTreeMap<String, String>,
    ) -> Result<Option<EcosystemId>, String> {
        let language = rule.scope.language.as_ref().and_then(|l| self.catalog.ecosystems().languages.get(l));
        let enforcements: Vec<&Enforcement> = rule.enforce.iter().collect();
        let Some(types) = type_tools(language, &enforcements, self.catalog)
            .into_iter()
            .find_map(|tool| self.catalog.tool(tool).and_then(|t| t.serve.as_ref()?.types.as_ref()))
        else {
            return Ok(None);
        };
        let ecosystem =
            types.package.as_ref().map(|p| p.ecosystem.clone()).or_else(|| language.and_then(|l| l.ecosystem.clone()));
        let Some(tests) = &types.tests else {
            return Ok(ecosystem);
        };
        for (eco, (name, version)) in ecosystem.iter().flat_map(|eco| tests.defaults.iter().map(move |d| (eco, d))) {
            if !packages.iter().any(|(e, p)| e == eco && &p.name == name) {
                packages.push((eco.clone(), TestPackage { name: name.clone(), version: version.clone() }));
            }
        }
        let mine: Vec<&TestPackage> =
            packages.iter().filter(|(e, _)| Some(e) == ecosystem.as_ref()).map(|(_, p)| p).collect();
        let prefix = tests.types.as_deref();
        let dependencies: serde_json::Map<String, Value> =
            mine.iter().map(|p| (p.name.clone(), json!(p.version))).collect();
        let types: Vec<&str> = mine.iter().filter_map(|p| p.name.strip_prefix(prefix?)).collect();
        let requirement = |p: &TestPackage| match &tests.requirement {
            None => p.name.clone(),
            Some(written) => written.fill(|h| match h {
                RequirementHole::Name => p.name.as_str().into(),
                RequirementHole::Version => p.version.as_str().into(),
            }),
        };
        let requirements = mine.iter().map(|p| requirement(p)).collect::<Vec<_>>().join(", ");
        let value = |h: &TestFileHole| match h {
            TestFileHole::Dependencies => json!(dependencies),
            TestFileHole::Types => json!(types),
            TestFileHole::Requirements => json!(requirements),
        };
        for (path, form) in &tests.files {
            if head.contains_key(path) || files.contains_key(path) {
                continue;
            }
            let text = match form {
                TestFile::Text { text } => text.fill(|h| match h {
                    TestFileHole::Requirements => requirements.as_str().into(),
                    other => value(other).to_string().into(),
                }),
                TestFile::Json { json } => {
                    let filled = json.fill(&|h| Given::Value(value(h))).unwrap_or_default();
                    format!("{}\n", pretty(&filled))
                }
            };
            head.insert(path.clone(), text);
        }
        Ok(ecosystem)
    }
}

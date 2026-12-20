//! What a rule case's project holds besides the case: its `forge.yaml`, the type service's test project, and the
//! ecosystems its tools read.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::ToolId;
use forge_project::packs::ids::EcosystemId;
use forge_project::packs::model::condition::Atom;
use forge_project::packs::model::items::{Action, Enforcement, Rule, type_tools};
use forge_project::packs::model::support::SourceSpec;
use forge_project::packs::model::tool_serve::TestFile;
use forge_sdk::ecosystem::TestPackage;
use serde_json::{Value, json};

use forge_project::PROJECT_FILE;

use super::RuleCases;
use crate::forge_yaml::Entry;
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
    // decisions adds the rule's (10.82).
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
    crate::forge_yaml::record(Some(&text), &[Entry::Project(rule.id.to_string())])
        .map_err(|_| format!("{PROJECT_FILE}: decisions is not a mapping"))
}

/// The values a type-service tool's test project files are filled with.
struct Fill {
    dependencies: serde_json::Map<String, Value>,
    types: Vec<Value>,
    requirements: String,
}

impl Fill {
    fn text(&self, t: &str) -> String {
        forge_core::template::fill(t, &[("requirements", &self.requirements)])
    }

    fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) if s == "{dependencies}" => Value::Object(self.dependencies.clone()),
            Value::String(s) if s == "{types}" => Value::Array(self.types.clone()),
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), self.json(x))).collect()),
            other => other.clone(),
        }
    }
}

impl RuleCases<'_> {
    /// The tools a rule's enforcements run: their tool checks', their actions', an extension's code entry's, and
    /// those a shell command names in `{op:<tool>/<op>}`.
    fn tools_run(&self, rule: &Rule) -> Vec<ToolId> {
        let mut tools: Vec<ToolId> = Vec::new();
        for e in &rule.enforce {
            tools.extend(e.tool_check().map(|t| t.tool.clone()));
            for a in e.actions() {
                tools.extend(a.tools().iter().cloned());
                match a {
                    Action::Extension { code, .. } => {
                        tools.extend(
                            self.catalog.code_entry(code.kind(), code.name()).into_iter().flat_map(|c| c.tools.clone()),
                        );
                    }
                    Action::Shell { script, .. } => tools.extend(
                        script
                            .split("{op:")
                            .skip(1)
                            .filter_map(|s| s.split_once('/').and_then(|(t, _)| ToolId::parse(t).ok())),
                    ),
                    Action::Tool { .. } | Action::Function { .. } => {}
                }
            }
        }
        tools
    }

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
        if self.tools_run(rule).iter().any(from_project) {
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
        let ecosystem = types
            .package
            .as_ref()
            .map(|p| EcosystemId::parse(&p.ecosystem).map_err(|e| e.to_string()))
            .transpose()?
            .or_else(|| language.and_then(|l| l.ecosystem.clone()));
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
        let requirement = tests.requirement.as_deref().unwrap_or("{name}");
        let fill = Fill {
            dependencies: mine.iter().map(|p| (p.name.clone(), Value::String(p.version.clone()))).collect(),
            types: mine
                .iter()
                .filter_map(|p| prefix.and_then(|x| p.name.strip_prefix(x)))
                .map(|t| Value::String(t.to_owned()))
                .collect(),
            requirements: mine
                .iter()
                .map(|p| forge_core::template::fill(requirement, &[("name", &p.name), ("version", &p.version)]))
                .collect::<Vec<_>>()
                .join(", "),
        };
        for (path, form) in &tests.files {
            if head.contains_key(path) || files.contains_key(path) {
                continue;
            }
            let text = match form {
                TestFile::Text { text } => fill.text(text),
                TestFile::Json { json } => format!("{}\n", pretty(&fill.json(json))),
            };
            head.insert(path.clone(), text);
        }
        Ok(ecosystem)
    }
}

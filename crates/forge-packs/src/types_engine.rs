//! A language's types engine server (§15): its adapter's `types_engine` section, only the
//! built-in packs' (what it asks of the server is its pack's code). The engine (forge-engine's
//! daemon) is generic: it keeps one server per language the section names, starts it as the
//! section says, and hands the questions to the pack's code (`code`, declared in its
//! ecosystem's `code.types`). Which command, its arguments, its protocol, the documents'
//! language ids, the capabilities it is told of, its configuration and the project package it
//! runs from are the section's:
//!
//! ```yaml
//! types_engine:
//!   engine: python            # the language table's `types.engine`
//!   code: ty                  # the pack's code that asks it
//!   label: Python             # "the Python types engine"
//!   server: ty                # its name until it answers
//!   servers:
//!     - {name: ty server, run: [pinned], args: [server], protocol: lsp, …}
//! ```
//!
//! The built-in adapters' sections are indexed at build time (the adapters' index holds each one
//! as JSON), so the checker and the hooks read them without parsing a pack.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The section, as an adapter file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesEngine {
    /// The engine it is: the language table's `types.engine` of the languages it serves.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub engine: String,
    /// The pack's code that asks it (its ecosystem's `code.types`).
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub code: String,
    /// How the engine is named to the person: "the <label> types engine".
    pub label: String,
    /// The server's name until it answers with its own.
    pub server: String,
    /// Load the project in the background once the server started (questions first): one file
    /// of each project its code lists.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preload: bool,
    /// The extensions of the changed files it is told of; none: every changed file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch: Vec<String>,
    /// The project's package it runs (its servers' `script` and `native` are in it), found as
    /// the ecosystem's `environment` and `installed` say, from the repository root up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<TypesPackage>,
    /// The runtimes a `script` runs on, the first on the PATH.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtimes: Vec<String>,
    /// Its servers, the first whose `version` holds for the package's.
    pub servers: Vec<TypesServer>,
    /// The project a rule's type-checked examples run in (§11.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub examples: Option<ExamplesProject>,
}

/// The project's package an engine runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesPackage {
    /// The ecosystem id (`npm`).
    pub ecosystem: String,
    /// The package's name (`typescript`).
    pub name: String,
    /// Why the engine cannot run without it, when the root has it not installed (a note).
    pub missing: String,
    /// Why the server did not start without it (`{name}`, the package's name).
    pub absent: String,
}

/// One server of an engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesServer {
    /// Its name in "<name> did not start".
    pub name: String,
    /// It serves these major versions of the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<Majors>,
    /// What it runs, the first that is there: Forge's pinned tool of the adapter (`pinned`),
    /// an executable of the package's installs (`native`), a script of the package on a runtime
    /// (`script`).
    pub run: Vec<Run>,
    /// Why it cannot run (`{version}`: the package's), when nothing of `run` is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
    /// The arguments after what it runs (`[server]`, `[--lsp, --stdio]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// How it talks: `lsp` (the engine's), or a protocol of the pack's code.
    pub protocol: String,
    /// A document's language id by its extension (`*`: any other).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub languages: BTreeMap<String, String>,
    /// LSP: the client's `textDocument` capabilities it is told of.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub capabilities: Value,
    /// LSP: the answer to its `workspace/configuration` of each section (`"{settings}"`: the
    /// settings the pack's code gives).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub configuration: BTreeMap<String, Value>,
    /// Another protocol: what it is configured with once started.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub configure: Value,
    /// The codes of its diagnostics that mark a deprecated use (`where deprecated`, §15.7),
    /// for a pack's code that reads them so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deprecated: Vec<i64>,
}

/// A range of major versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Majors {
    /// The least major version served (`7`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// The greatest major version served (`6`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

impl Majors {
    pub fn holds(&self, major: u32) -> bool {
        self.min.is_none_or(|n| major >= n) && self.max.is_none_or(|n| major <= n)
    }
}

/// What a server runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Run {
    /// `pinned`: Forge's pinned copy of the adapter's tool.
    Pinned(PinnedWord),
    /// An executable below a `node_modules` of the package's directory or of a directory above
    /// it: `{platform}` and `{arch}` as `platforms` and `arches` name this machine's.
    Native {
        /// The executable's path, `{platform}` and `{arch}` this machine's (`@typescript/typescript-{platform}-{arch}/lib/tsc`).
        native: String,
        /// The name `{platform}` takes for each Rust OS name (`macos: darwin`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        platforms: BTreeMap<String, String>,
        /// The name `{arch}` takes for each Rust architecture name (`aarch64: arm64`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        arches: BTreeMap<String, String>,
    },
    /// A script of the package, run by the first of the engine's `runtimes`.
    Script {
        /// The script's path in the package (`lib/tsserver.js`).
        script: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PinnedWord {
    Pinned,
}

/// The project a rule's type-checked examples run in: its files, as templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExamplesProject {
    /// Each file, by path: a `text` (`{requirements}`: each dependency as `requirement` says,
    /// joined by `, `), or a `json` value (a string `"{dependencies}"`: the dependencies, name →
    /// version, then `defaults`; `"{types}"`: the dependencies' names below `types`), written
    /// pretty in the order written.
    pub files: BTreeMap<String, ExampleFile>,
    /// A dependency in `{requirements}` (`{name}`, `{version}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirement: Option<String>,
    /// The dependencies every examples' project has unless its rule names them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defaults: BTreeMap<String, String>,
    /// The prefix of the type packages `{types}` lists, without it (`@types/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ExampleFile {
    Text {
        /// The file's text, a template (`{requirements}`).
        text: String,
    },
    Json {
        /// The file's JSON value, written pretty (`"{dependencies}"`, `"{types}"` filled).
        json: Value,
    },
}

impl ExamplesProject {
    /// The files for these dependencies (name, version), in order.
    pub fn render(&self, deps: &[(String, String)]) -> BTreeMap<String, String> {
        let mut all: Vec<(String, String)> = deps.to_vec();
        for (n, v) in &self.defaults {
            if !all.iter().any(|(d, _)| d == n) {
                all.push((n.clone(), v.clone()));
            }
        }
        let requirements: Vec<String> = deps
            .iter()
            .map(|(n, v)| {
                forge_core::template::fill_with(
                    self.requirement.as_deref().unwrap_or("{name}"),
                    &[("name", n), ("version", v)],
                )
            })
            .collect();
        let types: Vec<Value> = self
            .types
            .as_deref()
            .map(|p| {
                deps.iter()
                    .filter_map(|(n, _)| n.strip_prefix(p).map(|t| Value::String(t.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        fn fill(v: &Value, deps: &[(String, String)], types: &[Value]) -> Value {
            match v {
                Value::String(s) if s == "{dependencies}" => Value::Object(
                    deps.iter()
                        .map(|(n, v)| (n.clone(), Value::String(v.clone())))
                        .collect(),
                ),
                Value::String(s) if s == "{types}" => Value::Array(types.to_vec()),
                Value::Array(a) => Value::Array(a.iter().map(|x| fill(x, deps, types)).collect()),
                Value::Object(m) => Value::Object(
                    m.iter()
                        .map(|(k, x)| (k.clone(), fill(x, deps, types)))
                        .collect(),
                ),
                x => x.clone(),
            }
        }
        self.files
            .iter()
            .map(|(path, f)| {
                let text = match f {
                    ExampleFile::Text { text } => {
                        text.replace("{requirements}", &requirements.join(", "))
                    }
                    ExampleFile::Json { json } => {
                        format!("{:#}\n", fill(json, &all, &types))
                    }
                };
                (path.clone(), text)
            })
            .collect()
    }
}

impl TypesServer {
    /// A document's language id (`languages` by its extension, else `*`).
    pub fn language_id(&self, file: &std::path::Path) -> &str {
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        self.languages
            .get(ext)
            .or_else(|| self.languages.get("*"))
            .map_or("", String::as_str)
    }
}

/// The built-in engines' sections, by engine (the adapters' index).
pub fn builtin(engine: &str) -> Option<(&'static str, TypesEngine)> {
    let (tool, json) = crate::adapter::builtin_types_engine(engine)?;
    let t: TypesEngine = serde_json::from_str(json).ok()?;
    Some((tool, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_render_their_dependencies() {
        let p: ExamplesProject = serde_json::from_value(serde_json::json!({
            "files": {
                "package.json": {"json": {"name": "examples", "devDependencies": "{dependencies}"}},
                "tsconfig.json": {"json": {"compilerOptions": {"types": "{types}"}}},
                "pyproject.toml": {"text": "dependencies = [{requirements}]\n"}
            },
            "requirement": "\"{name}=={version}\"",
            "defaults": {"typescript": "5.9.3"},
            "types": "@types/"
        }))
        .unwrap();
        let f = p.render(&[
            ("zod".into(), "3.0.0".into()),
            ("@types/node".into(), "22.0.0".into()),
        ]);
        assert_eq!(
            f["package.json"],
            "{\n  \"name\": \"examples\",\n  \"devDependencies\": {\n    \"zod\": \"3.0.0\",\n    \"@types/node\": \"22.0.0\",\n    \"typescript\": \"5.9.3\"\n  }\n}\n"
        );
        assert!(f["tsconfig.json"].contains("\"node\""));
        assert_eq!(
            f["pyproject.toml"],
            "dependencies = [\"zod==3.0.0\", \"@types/node==22.0.0\"]\n"
        );
    }
}

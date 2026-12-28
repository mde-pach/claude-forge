//! What Forge serves from a bundled tool: a language server of the type service (`language_server`, 06.125), an MCP
//! server for Claude Code (`mcp`, 06.138); and how a server is obtained (06.123). The same types are the file's schema
//! and the model.

use std::collections::BTreeMap;

use forge_core::glob::{Glob, Globs};
use forge_core::ids::ToolId;
use forge_core::json_template::JsonTemplate;
use forge_core::template::Template;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fields::{OneOrMany, one_or_many};
use crate::model::condition::{Condition, Run as AtRun};
use crate::model::package::PackageOf;
use crate::model::tool_ops::ValueHole;
use forge_core::holes;

holes! {
    /// What an MCP server's project files name.
    pub McpFileHole in program {
        /// The repository's name, as JSON.
        Name,
        /// The ids of the languages that hold, as a JSON list.
        Languages,
    }
    /// What a language's entry in an MCP server's settings names.
    pub CommandHole {
        /// The command of Forge's language server, a list of words.
        Command,
    }
}

/// A file of a package, the server's program or one it names: in the project's copy of the package, else in Forge's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageFile {
    /// The package, in the unit's environment, and the versions it is taken from: `npm:typescript >=7.0.0-0`.
    pub package: PackageOf,
    /// The file, in the package's folder (its links followed). A glob that matches several files matches none.
    #[schemars(with = "String")]
    pub file: Glob,
    /// The tools that can run it, the first available; absent: it runs by itself.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub runs_on: Vec<ToolId>,
    /// The tool whose `pin` is the copy Forge uses when the project has none; left out, this file's own, when it has a
    /// `pin` of that package.
    #[schemars(with = "Option<String>")]
    pub pinned_by: Option<ToolId>,
}

/// One place, or several tried in order (06.123).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Candidates {
    /// One.
    One(PackageFile),
    /// Several.
    Many(#[schemars(length(min = 1))] Vec<PackageFile>),
}

impl Candidates {
    /// They, in order.
    pub fn as_slice(&self) -> &[PackageFile] {
        match self {
            Candidates::One(c) => std::slice::from_ref(c),
            Candidates::Many(c) => c,
        }
    }

    fn as_mut_slice(&mut self) -> &mut [PackageFile] {
        match self {
            Candidates::One(c) => std::slice::from_mut(c),
            Candidates::Many(c) => c,
        }
    }
}

/// What a server is: a tool, or a program of a package.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Run {
    /// A tool, as Forge finds it for a rule.
    Tool(#[schemars(with = "String")] ToolId),
    /// A program: the first candidate there is.
    Program(Candidates),
}

/// The tool's language server, which the type service runs: it answers the language's code questions (`code`), the
/// operations it serves, and the editors and MCP servers relayed to it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LanguageServer {
    /// The languages it reads, by their names in `languages`; `*` is every file the rule asks about, whatever its
    /// language.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub language: Vec<String>,
    /// The programs it can be, by name (`ty server`): the first the project has.
    #[schemars(with = "BTreeMap<String, Server>", extend("minProperties" = 1))]
    pub servers: IndexMap<String, Server>,
    /// What the project of a pack test needs for the server to answer.
    pub tests: Option<ServerTests>,
    /// The files it reads, worked out from `language` (06.128).
    #[serde(skip)]
    #[schemars(skip)]
    pub reads: Reads,
}

/// Every language, where a server names none.
pub(crate) const EVERY: &str = "*";

impl LanguageServer {
    /// The tools whose pin its servers may run on or name (06.99), each with the package it is a copy of.
    pub fn pins(&self) -> impl Iterator<Item = (&ToolId, &PackageOf)> {
        self.servers.values().flat_map(Server::candidates).filter_map(|c| Some((c.pinned_by.as_ref()?, &c.package)))
    }

    /// Makes `tool` the one whose pin is Forge's copy of `package`, for each of its files that names none.
    pub(crate) fn pinned_by(&mut self, tool: &ToolId, package: &PackageOf) {
        let own = |c: &PackageFile| c.package.ecosystem == package.ecosystem && c.package.name == package.name;
        for server in self.servers.values_mut() {
            let run = match &mut server.run {
                Some(Run::Program(c)) => c.as_mut_slice(),
                Some(Run::Tool(_)) | None => &mut [],
            };
            let files = run.iter_mut().chain(server.files.values_mut().flat_map(Candidates::as_mut_slice));
            for file in files.filter(|c| c.pinned_by.is_none() && own(c)) {
                file.pinned_by = Some(tool.clone());
            }
        }
    }
}

/// The files a server reads: those of a change of which it is told, those it is shown and asked about (06.128, 06.155,
/// 06.156), each with the name the protocol gives its language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reads {
    /// The languages: their names, their files, and the protocol's names by extension.
    pub(crate) languages: Vec<(String, Globs, BTreeMap<String, String>)>,
    /// It reads every other file too.
    pub(crate) every: bool,
}

impl Reads {
    /// The protocol's name of the language of the file at `path`, from the root; `None`: the server does not read it.
    pub fn language_id(&self, path: &str) -> Option<&str> {
        let name = forge_core::relpath::name_of(path);
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
        let named = self.languages.iter().find_map(|(_, _, ids)| ids.get(extension));
        let of = || self.languages.iter().find(|(_, files, _)| files.is_match(name)).map(|(language, _, _)| language);
        // what the protocol calls a file of no language
        named.or_else(of).map(String::as_str).or_else(|| self.every.then_some("plaintext"))
    }
}

/// The folder a server opens (06.124).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Opens {
    /// The unit's: its project root's directory when it runs in that project's environments, else its own.
    #[default]
    Unit,
    /// The repository's, so every unit shares the server.
    Repository,
}

/// One language server.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// The `type-service` pack code that asks it the language's code questions. Absent: it only answers the operations
    /// it serves (06.155) and the clients relayed to it (06.133).
    pub code: Option<String>,
    /// What runs. Absent: the tool itself.
    pub run: Option<Run>,
    /// Its arguments. They name its unit's values, its `files` and `personal_layer`; one naming a value that has none is
    /// left out.
    #[serde(default)]
    pub args: Vec<Template<ValueHole>>,
    /// Files its `args`, `configuration` and `initialization_options` name (`{<name>}`), each the first candidate there
    /// is.
    #[serde(default)]
    pub files: BTreeMap<String, Candidates>,
    /// The folder it opens: its unit's, or the repository's for a server that finds each file's configuration itself.
    #[serde(default)]
    pub opens: Opens,
    /// Its settings, by section: its answers to `workspace/configuration`. Their strings name values as `args` do
    /// (06.152).
    #[serde(default)]
    pub configuration: BTreeMap<String, JsonTemplate<ValueHole>>,
    /// Its `initializationOptions`; their strings name values as `args` do (06.152).
    #[serde(default)]
    pub initialization_options: BTreeMap<String, JsonTemplate<ValueHole>>,
}

impl Server {
    /// Every place its program and its files are looked for.
    pub(crate) fn candidates(&self) -> impl Iterator<Item = &PackageFile> {
        let run = match &self.run {
            Some(Run::Program(c)) => c.as_slice(),
            Some(Run::Tool(_)) | None => &[],
        };
        run.iter().chain(self.files.values().flat_map(Candidates::as_slice))
    }
}

/// The project that tests of rules asking a language server run in.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServerTests {
    /// Packages every case has, each at one version: `npm:typescript 5.9.3`. A case's own `deps` come first.
    #[serde(default)]
    pub deps: Vec<PackageOf>,
    /// Files every case has, by path; those it writes itself come first.
    #[serde(default)]
    pub files: IndexMap<String, String>,
}

/// An MCP server for Claude Code sessions, named by the tool's id. It starts in the repository's folder.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, bound = "W: Deserialize<'de>")]
#[schemars(rename = "Mcp")]
pub struct Mcp<W = Condition<AtRun>> {
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The variable naming its home, the folder of its settings and of what it keeps: one of Forge's cache.
    pub home_variable: Option<String>,
    /// Its settings file, in its home.
    pub settings: Option<McpSettings>,
    /// The files it needs in the repository, by path.
    #[serde(default)]
    pub files: IndexMap<String, Template<McpFileHole>>,
    /// The folders it writes in the repository while it runs, which git ignores.
    #[serde(default)]
    pub state: Vec<String>,
    /// The languages it can read, by the id it gives them.
    #[serde(default)]
    pub languages: IndexMap<String, McpLanguage<W>>,
    /// Its tools, as the agent sees them.
    #[serde(default)]
    pub tools: McpTools,
    /// The Claude Code plugins that would give the agent a second one.
    #[serde(default)]
    pub conflicting_plugins: Vec<String>,
}

/// A language an MCP server can read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "McpLanguage")]
pub struct McpLanguage<W = Condition<AtRun>> {
    /// Where the project has it: the condition holds in one of its units.
    pub when: W,
    /// The tool whose `language_server` Forge gives it. Absent: it uses its own.
    #[schemars(with = "Option<String>")]
    pub server: Option<ToolId>,
}

/// An MCP server's settings file.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpSettings {
    /// Its name.
    pub file: String,
    /// Keys Forge writes when the file has none.
    #[serde(default)]
    pub default: IndexMap<String, Value>,
    /// Keys Forge writes each time the server starts, with an entry for each language Forge has a server for.
    #[serde(default)]
    pub set: IndexMap<String, PerLanguage>,
}

/// A map with one entry for each language Forge has a server for, by its id.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerLanguage {
    /// The entry of one language.
    #[serde(rename = "{language}")]
    pub entry: IndexMap<String, JsonTemplate<CommandHole>>,
}

/// An MCP server's tools, as the agent sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpTools {
    /// The inputs that name the files a tool reads or changes, each a path or a list of paths (04.97).
    #[serde(default)]
    pub path_inputs: Vec<String>,
    /// Tools that read. A tool neither here nor in `edit` may read or change the files it names (04.97).
    #[serde(default)]
    pub read: Vec<String>,
    /// Tools that edit the file they name, each with what its inputs say of the file's text.
    #[serde(default)]
    pub edit: IndexMap<String, McpEdit>,
    /// Tools refused, with what is said.
    #[serde(default)]
    pub(crate) refused: Vec<Refused>,
}

/// The inputs of an edit tool that tell its file's text after the edit. With none, the edit is judged once made (09.50).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("dependentRequired" = {"old": ["new"], "new": ["old"], "all": ["old"], "if_input": ["old"]}))]
pub struct McpEdit {
    /// The input holding the file's whole new text.
    pub content: Option<String>,
    /// The input holding the text replaced.
    pub old: Option<String>,
    /// The input holding what replaces it.
    pub new: Option<String>,
    /// The input that, `true`, replaces every occurrence; else the first.
    pub all: Option<String>,
    /// The values a call's inputs must have for `old` to be the text itself, not a pattern.
    #[serde(default)]
    pub if_input: IndexMap<String, Value>,
}

/// Tools of an MCP server the guard refuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    /// The tools.
    pub(crate) tools: Vec<String>,
    /// What is said.
    pub(crate) says: String,
}

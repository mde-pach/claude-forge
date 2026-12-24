//! The launch candidates of a tool's `serve` section (06.120, 06.123): one way each to obtain a file or command a
//! server needs, checked when the tool file is loaded. The same types are the file's schema and the model.

use forge_core::glob::{Glob, GlobTemplate};
use forge_core::ids::{EcosystemId, ToolId};
use forge_core::json_template::JsonTemplate;
use forge_core::template::Template;
use forge_core::version::Version;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fields::{True, marker};
use crate::model::holes::holes;
use crate::model::tool_ops::ValueHole;
use crate::model::tool_provision::{PackageHole, VersionHole};

holes! {
    /// What a native binary's path names.
    PlatformHole {
        /// The platform, as the release names it.
        Platform,
        /// The architecture, as the release names it.
        Arch,
    }
    /// How a package is written among a test project's requirements.
    RequirementHole {
        /// Its name.
        Name,
        /// Its version.
        Version,
    }
    /// What a file of a test project names.
    TestFileHole in program {
        /// The packages, an object of their versions by name.
        Dependencies,
        /// The type-only packages, a list of their names without their prefix.
        Types,
        /// The packages, each written as `requirement` says, joined by `, `.
        Requirements,
    }
    /// What an MCP server's project files name.
    McpFileHole in program {
        /// The repository's name, as JSON.
        Name,
        /// The ids of the languages that hold, as a JSON list.
        Languages,
    }
    /// What an MCP server's words name.
    RootHole {
        /// The repository, absolute.
        Root,
    }
    /// What an argument of an MCP server names.
    ProjectHole {
        /// The words naming its project.
        Project,
    }
    /// What a language's entry in an MCP server's settings names.
    CommandHole {
        /// The command of Forge's language server, a list of words.
        Command,
    }
}

/// A version condition on a project's installed package: its major in `min`..=`max`, or `absent` when it is not
/// installed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageVersion {
    /// The ecosystem.
    #[schemars(with = "String")]
    pub ecosystem: EcosystemId,
    /// The package.
    pub package: String,
    /// The lowest major.
    pub(crate) min: Option<u64>,
    /// The highest major.
    pub(crate) max: Option<u64>,
    /// Whether the condition also holds when the package is not installed.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub(crate) absent: bool,
}

impl PackageVersion {
    /// Whether the condition holds on the installed version.
    pub fn holds(&self, installed: Option<&Version>) -> bool {
        match installed {
            None => self.absent,
            Some(v) => {
                let major = v.major();
                self.min.is_none_or(|m| major >= m) && self.max.is_none_or(|m| major <= m)
            }
        }
    }
}

/// Platform or architecture names: as Forge names them, or mapped to the release's names.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Names")]
enum NamesFile {
    List(Vec<String>),
    Map(IndexMap<String, String>),
}

/// Platform or architecture names a native candidate supports, as Forge names them, each with the release's name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "NamesFile")]
#[schemars(with = "NamesFile")]
pub struct Names(pub Vec<(String, String)>);

impl From<NamesFile> for Names {
    fn from(f: NamesFile) -> Names {
        match f {
            NamesFile::List(l) => Names(l.into_iter().map(|s| (s.clone(), s)).collect()),
            NamesFile::Map(m) => Names(m.into_iter().collect()),
        }
    }
}

impl Names {
    /// The release's name for Forge's `name`, if supported.
    pub fn release_name(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ToolCandidate {
    #[schemars(with = "String")]
    tool: ToolId,
    #[schemars(with = "Option<String>")]
    file: Option<Glob>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProjectCandidate {
    #[schemars(with = "String")]
    project: Glob,
    version: Option<PackageVersion>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NativeCandidate {
    native: GlobTemplate<PlatformHole>,
    platforms: Option<Names>,
    arches: Option<Names>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ScriptCandidate {
    #[schemars(with = "String")]
    script: Glob,
}

/// One way to obtain a file or command a server needs.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Candidate")]
enum CandidateFile {
    Tool(ToolCandidate),
    Project(ProjectCandidate),
    Native(NativeCandidate),
    Script(ScriptCandidate),
}

/// One way to obtain a file or command a server needs (06.123).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "CandidateFile")]
#[schemars(with = "CandidateFile")]
pub enum Candidate {
    /// A tool Forge resolves, and optionally a file of its install.
    Tool {
        /// The tool.
        tool: ToolId,
        /// A file relative to the install directory.
        file: Option<Glob>,
    },
    /// A file of the project (repository-relative, under the unit), with a condition on an installed package.
    Project {
        /// The file.
        path: Glob,
        /// The condition.
        version: Option<PackageVersion>,
    },
    /// A native binary of a package, on the platforms it supports.
    Native {
        /// The file.
        native: GlobTemplate<PlatformHole>,
        /// Supported platforms.
        platforms: Option<Names>,
        /// Supported architectures.
        arches: Option<Names>,
    },
    /// A package's script, run by a runtime tool.
    Script {
        /// The script file.
        script: Glob,
    },
}

impl From<CandidateFile> for Candidate {
    fn from(f: CandidateFile) -> Candidate {
        match f {
            CandidateFile::Tool(c) => Candidate::Tool { tool: c.tool, file: c.file },
            CandidateFile::Project(c) => Candidate::Project { path: c.project, version: c.version },
            CandidateFile::Native(c) => {
                Candidate::Native { native: c.native, platforms: c.platforms, arches: c.arches }
            }
            CandidateFile::Script(c) => Candidate::Script { script: c.script },
        }
    }
}

/// What Forge serves from a bundled tool (spec 06 Formats, `serve`): a type service, a language server for the hub,
/// an MCP server.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub struct Serve {
    /// The type service's language (06.125).
    pub types: Option<TypesServe>,
    /// The languages editors and MCP servers reach one of its servers for (06.133).
    pub lsp: Option<LspServe>,
    /// The MCP server (06.138).
    pub mcp: Option<McpServe>,
}

/// `serve.types`: a language of the type service.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesServe {
    /// The `type-service` code entry asking its code questions; absent: its server only answers the operations it
    /// serves (06.155).
    pub(crate) code: Option<String>,
    /// The language's name.
    pub language: String,
    /// How notes name it.
    pub label: String,
    /// Whether its server loads the project in the background once started.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub preload: bool,
    /// Which files are its language's.
    pub watch: Watch,
    /// The project package its servers come from.
    pub package: Option<TypesPackage>,
    /// The runtime tools that may run a script candidate.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub runtimes: Vec<ToolId>,
    /// Its servers, by the package's major version.
    #[schemars(length(min = 1))]
    pub(crate) servers: Vec<TypesServer>,
    /// The project its pack test cases run in.
    pub tests: Option<TypesTests>,
}

impl TypesServe {
    /// The first server whose `version` range holds for the package's major version (06.125); without a package,
    /// the first without a range.
    pub fn server_for(&self, major: Option<u64>) -> Option<&TypesServer> {
        self.servers.iter().find(|s| match (major, &s.version) {
            (Some(m), v) => v.as_ref().is_none_or(|v| v.holds(m)),
            (None, v) => v.as_ref().is_none_or(Majors::is_any),
        })
    }

    /// Its server named `name`.
    pub(crate) fn server(&self, name: &str) -> Option<&TypesServer> {
        self.servers.iter().find(|s| s.name == name)
    }
}

/// The files of a server's language, by their extensions (at least one): those a change of which it is told, those it
/// is shown and asked about (06.128, 06.155, 06.156).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
#[schemars(extend("minItems" = 1))]
pub struct Watch(Vec<String>);

impl Watch {
    /// Whether `path` is one of them.
    pub fn takes(&self, path: &str) -> bool {
        let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str());
        ext.is_some_and(|e| self.0.iter().any(|w| w == e))
    }
}

impl TryFrom<Vec<String>> for Watch {
    type Error = &'static str;

    fn try_from(extensions: Vec<String>) -> Result<Watch, &'static str> {
        if extensions.is_empty() { Err("names no extension") } else { Ok(Watch(extensions)) }
    }
}

impl From<Watch> for Vec<String> {
    fn from(watch: Watch) -> Vec<String> {
        watch.0
    }
}

/// The project package a type service's servers come from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesPackage {
    /// The ecosystem.
    #[schemars(with = "String")]
    pub ecosystem: EcosystemId,
    /// The package.
    pub name: String,
    /// What is said when no server fits its version.
    pub missing: Template<VersionHole>,
    /// What is said when it is not installed.
    pub absent: String,
}

/// A range of major versions, each end optional.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Majors {
    /// The lowest major.
    pub(crate) min: Option<u64>,
    /// The highest major.
    pub(crate) max: Option<u64>,
}

impl Majors {
    /// Whether `major` is in the range.
    pub(crate) fn holds(&self, major: u64) -> bool {
        self.min.is_none_or(|m| major >= m) && self.max.is_none_or(|m| major <= m)
    }

    /// Whether it names no end.
    pub(crate) fn is_any(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

/// The folder a type service's server opens (06.124).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ServerRoot {
    /// The unit's: its project root's directory when it runs in that project's environments, else its own.
    #[default]
    Unit,
    /// The repository's: every unit shares the server.
    Repository,
}

/// One server of a type service.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesServer {
    /// Its name (`ty server`).
    pub name: String,
    /// The package majors it serves.
    pub(crate) version: Option<Majors>,
    /// Its launch candidates.
    #[schemars(length(min = 1))]
    pub run: Vec<Candidate>,
    /// What is said when no candidate is available.
    pub missing: Option<Template<VersionHole>>,
    /// Its arguments after the candidate; its unit's values, its `paths` and its `personal_layer` by name, one naming a
    /// value that has none left out.
    #[serde(default)]
    pub args: Vec<Template<ValueHole>>,
    /// The folder it opens (06.124): its unit's, or the repository's for a server that finds each file's
    /// configuration itself, so the units share it.
    #[serde(default)]
    pub root: ServerRoot,
    /// The protocol, for a `type-service` code that speaks several; absent: the code's own default.
    pub protocol: Option<String>,
    /// Its language ids, by file extension.
    #[serde(default)]
    pub languages: IndexMap<String, String>,
    /// The text-document capabilities it is initialized with.
    pub capabilities: Option<Value>,
    /// Its answers to `workspace/configuration`, by section; its strings name values as templates do (06.152).
    #[serde(default)]
    pub configuration: IndexMap<String, JsonTemplate<ValueHole>>,
    /// Its `initializationOptions`; its strings name values as templates do (06.152).
    #[serde(default)]
    pub initialization: IndexMap<String, JsonTemplate<ValueHole>>,
    /// Files its `args`, `configuration` and `initialization` name (`{<name>}`), each its first available
    /// launch candidate (06.123).
    #[serde(default)]
    pub paths: IndexMap<String, ServerPath>,
    /// What it is configured with once started.
    pub configure: Option<Value>,
    /// Its diagnostic codes that mean a deprecated symbol.
    #[serde(default)]
    pub deprecated: Vec<i64>,
}

/// The project a type service's pack test cases run in.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesTests {
    /// Files the case does not write, by path.
    pub files: IndexMap<String, TestFile>,
    /// How a package is written in `{requirements}`; absent: its name.
    pub requirement: Option<Template<RequirementHole>>,
    /// Packages every case gets, with their versions.
    #[serde(default)]
    pub defaults: IndexMap<String, String>,
    /// The prefix of type-only packages (`@types/`), listed in `{types}`.
    pub types: Option<String>,
}

/// A file of a type service's test project: a text, or JSON.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum TestFile {
    /// Its text.
    Text {
        /// The text.
        text: Template<TestFileHole>,
    },
    /// Its JSON.
    Json {
        /// The JSON.
        json: JsonTemplate<TestFileHole>,
    },
}

/// `serve.lsp`: the languages an LSP client is relayed to one of the tool's servers for.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LspServe {
    /// The languages it serves.
    #[schemars(length(min = 1))]
    pub languages: Vec<String>,
    /// The server of the tool's `serve.types` its clients are relayed to, by name.
    pub(crate) server: String,
}

/// A file a server's templates name.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServerPath {
    /// Its launch candidates.
    #[schemars(length(min = 1))]
    pub candidates: Vec<Candidate>,
    /// What is said when none is available.
    pub missing: Option<Template<VersionHole>>,
}

/// `serve.mcp`: an MCP server for Claude Code sessions.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpServe {
    /// Its name.
    pub server: String,
    /// How notes name it.
    pub label: String,
    /// Its languages.
    #[serde(default)]
    pub languages: Vec<McpLanguage>,
    /// Its project files, by path.
    #[serde(default)]
    pub files: IndexMap<String, Template<McpFileHole>>,
    /// How it starts.
    pub start: McpStart,
    /// Its home and settings file.
    pub home: Option<McpHome>,
    /// The inputs of its tools that name the files they read or change, each a path or a list of paths (04.97).
    #[serde(default)]
    pub(crate) paths: Vec<String>,
    /// Its tools, as the agent sees them.
    pub(crate) tools: Option<McpTools>,
    /// What its edit tools' inputs say of their file's text after the edit, by tool (04.97).
    #[serde(default)]
    pub(crate) edits: IndexMap<String, McpEdit>,
    /// What it conflicts with.
    pub conflicts: Option<McpConflicts>,
    /// The server's runtime-state directories in the repository (10.33).
    #[serde(default)]
    pub runtime: Vec<String>,
}

/// A language of an MCP server.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpLanguage {
    /// Its id.
    pub id: String,
    /// The pack whose activity makes it hold.
    pub pack: Option<String>,
    /// Root files whose presence makes it hold.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub files: Vec<Glob>,
    /// A condition on the project's package.
    pub version: Option<PackageVersion>,
    /// Who provides its language server.
    pub provider: Provider,
}

/// `{forge: [tool]}` (Forge provides the language server) or `server` (the MCP server's own).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Provider {
    /// Forge, through these tools.
    Forge(ForgeProvider),
    /// The server itself.
    Server(ServerProvider),
}

impl Provider {
    /// The tools Forge provides it through, when Forge does.
    pub fn forge(&self) -> Option<&[ToolId]> {
        match self {
            Provider::Forge(f) => Some(&f.forge),
            Provider::Server(_) => None,
        }
    }
}

/// Forge provides the language server, through these tools.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForgeProvider {
    /// The tools.
    #[schemars(with = "Vec<String>")]
    pub(crate) forge: Vec<ToolId>,
}

/// The MCP server provides its own language server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ServerProvider {
    /// `server`.
    Server,
}

/// How an MCP server starts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpStart {
    /// Its arguments.
    pub args: Vec<McpArg>,
    /// The project words Forge gives.
    #[serde(default)]
    pub project: Vec<Template<RootHole>>,
    /// The project words without Forge, from the working directory.
    #[serde(default)]
    pub from_cwd: Vec<String>,
    /// Its command without Forge, the same pinned package run by its installer.
    #[serde(default)]
    pub without_forge: Vec<Template<PackageHole>>,
}

/// An argument of an MCP server: a word, or `{project}`, the words naming its project (`project`, or `from_cwd` without
/// Forge).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline)]
pub enum McpArg {
    /// The project's words.
    Project,
    /// A word as written.
    Word(String),
}

impl TryFrom<String> for McpArg {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(word: String) -> Result<McpArg, String> {
        let written = Template::<ProjectHole>::parse(&word).map_err(|e| e.to_string())?;
        match (written.lone(), written.holes().next()) {
            (Some(ProjectHole::Project), _) => Ok(McpArg::Project),
            (None, None) => Ok(McpArg::Word(word)),
            (None, Some(_)) => Err(format!("{word}: {{project}} stands for words, so it is a whole word")),
        }
    }
}

/// An MCP server's home.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpHome {
    /// The variable naming it.
    pub variable: String,
    /// Its settings file.
    pub settings: Option<McpSettings>,
}

/// An MCP server's settings file: the section Forge owns.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpSettings {
    /// The file, in the home.
    pub file: String,
    /// The key whose section Forge writes.
    pub key: String,
    /// Each language's entry.
    pub entry: IndexMap<String, JsonTemplate<CommandHole>>,
    /// Keys a new file must have.
    #[serde(default)]
    pub required: IndexMap<String, Value>,
}

/// An MCP server's tools, as the agent sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpTools {
    /// Tools that read. A tool neither here nor in `edit` may read or change the files it names (04.97).
    #[serde(default)]
    pub read: Vec<String>,
    /// Tools that edit the file they name.
    #[serde(default)]
    pub edit: Vec<String>,
    /// Tools refused, with what is said.
    #[serde(default)]
    pub(crate) refused: Vec<Refused>,
}

/// What an MCP server's edit tool does to its file's text, by the names of its inputs. A tool whose inputs do not tell
/// the text has none (09.50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum McpEdit {
    /// The input holding the file's whole new text.
    Write(String),
    /// A text replaced by another.
    Replace(McpReplace),
}

/// The inputs of a tool that replaces a text of its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpReplace {
    /// The input holding the text replaced.
    pub find: String,
    /// The input holding what replaces it.
    pub with: String,
    /// The input that, `true`, replaces every occurrence; else the first.
    pub all: Option<String>,
    /// The inputs a call must have for `find` to hold the text itself (not a pattern); absent: it always does.
    #[serde(default)]
    pub literal: IndexMap<String, Value>,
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

/// What an MCP server conflicts with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpConflicts {
    /// Claude Code plugins.
    pub plugins: Vec<String>,
}

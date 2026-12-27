//! What items stand on: file roles (spec 03), tools (spec 06), command models (spec 06, read by the guard), and
//! pack data (spec 02).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use std::sync::Arc;

use forge_core::glob::{Glob, GlobTemplate};
use forge_core::keypath::Segments;
use forge_core::template::Template;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::hook::Saved;
use crate::ids::{CommandId, OpName, RoleName, ToolId};
use crate::model::Provenance;
use crate::model::condition::{Condition, Run};
use crate::model::package::PackageOf;
use crate::model::tool_audit::Audit;
use crate::model::tool_config::{CodeAt, Config, Location};
use crate::model::tool_findings::{Copies, Findings, FindingsOf, NotReady, Prepared};
use crate::model::tool_ops::{ValueHole, Word};
use crate::model::tool_pin::Pin;
use crate::model::tool_release::{ByRelease, Codes, Guide, Releases, Span};
use crate::model::tool_serve::{LanguageServer, Mcp};
use crate::model::tool_version::VersionRead;
use crate::model::values::{Globs, Pattern};

// ---------------------------------------------------------------------------------------------------------------
// Roles

/// What a role's files are, for the engine (spec 03 `roles/<name>.yaml`, 03.51).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub enum RoleMarker {
    /// Vendored code.
    Vendored,
    /// Excluded from every check.
    Excluded,
    /// Tests.
    Tests,
    /// Prose.
    Prose,
    /// A tool's cache.
    ToolCache,
    /// A type environment.
    TypeEnvironment,
    /// Packaging.
    Packaging,
    /// Lock files: every package manager's `locks` are files of it too, at any depth.
    Locks,
}

/// A named set of repository files (spec 03).
#[derive(Debug, Clone)]
pub struct Role {
    /// Its name.
    pub name: RoleName,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what the files are.
    pub description: String,
    /// The default patterns, relative to the unit holding the file (03.62).
    pub files: Globs,
    /// Patterns read from tools' configuration.
    pub config: Vec<crate::model::role_config::Part>,
    /// The umbrella roles that include it, resolved and acyclic.
    pub part_of: Vec<RoleName>,
    /// Its markers.
    pub markers: BTreeSet<RoleMarker>,
}

// ---------------------------------------------------------------------------------------------------------------
// Tools

/// What the name of a value of the unit's environment starts with, in a template (03.69).
pub(crate) const ENVIRONMENT_VALUE: &str = "environment.";

/// Where a tool's executable comes from (spec 06 `source`), tried in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The project's environments.
    Project,
    /// Forge's pin (`pin`).
    Pinned,
    /// The search path.
    Path,
}

/// A value a tool takes from another tool's operation (spec 06 `values`, 06.151): each non-empty line it prints.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromTool {
    /// The operation that gives them, `<tool>/<operation>`.
    #[schemars(with = "String")]
    pub run: OperationOf,
    /// The operation's arguments (filled as templates).
    #[serde(default)]
    pub with: Vec<Template<ValueHole>>,
    /// The files whose identities keep the answer across runs (filled as templates).
    #[serde(default)]
    pub kept_by: Vec<GlobTemplate<ValueHole>>,
}

/// An operation of a tool, written `<tool>/<operation>`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct OperationOf {
    /// The tool.
    pub tool: ToolId,
    /// Its operation.
    pub op: OpName,
}

impl TryFrom<String> for OperationOf {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, read at load")]
    fn try_from(text: String) -> Result<OperationOf, String> {
        let (tool, op) = text.split_once('/').ok_or_else(|| format!("{text:?} is not <tool>/<operation>"))?;
        let tool = ToolId::parse(tool).map_err(|e| e.to_string())?;
        Ok(OperationOf { tool, op: OpName::parse(op).map_err(|e| e.to_string())? })
    }
}

/// A tool that runs instead where its condition holds (spec 06.26).
#[derive(Debug, Clone)]
pub struct Substitute {
    /// The tool that runs.
    pub tool: ToolId,
    /// Where it does.
    pub when: Condition<Run>,
}

/// A declared operation (spec 06 `operations`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_excessive_bools, reason = "one field per marker of the file (06 Formats)")]
pub struct Operation {
    /// Its words, by release; what they name is what a caller gives it (`{1}`…, `{file}`, `{files}`, `{args}`).
    pub args: ByRelease<Vec<Word>>,
    /// Whether it reads standard input (`stdin: true`); never read as a usage error (06.48).
    #[serde(default)]
    pub stdin: bool,
    /// It formats bytes: reads them on standard input, prints them formatted, `{file}` naming their path (06.148).
    #[serde(default, deserialize_with = "crate::wire::marker")]
    #[schemars(with = "Option<crate::wire::True>")]
    pub formats: bool,
    /// How a running server answers it instead of its command line (06.155).
    pub served: Option<Served>,
    /// The names of the files it reads, of those it is given; without it, every one (06.71).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub reads: Vec<Glob>,
    /// Whether it runs in each directory of its files, once.
    #[serde(default, deserialize_with = "crate::wire::marker")]
    #[schemars(with = "Option<crate::wire::True>")]
    pub in_each_directory: bool,
    /// The package manifest (`go.mod`) of a tool that checks one project a run, the one it runs in, and never enters
    /// another below: it runs in each (06.168).
    pub in_each_project: Option<String>,
    /// The files Forge writes for the run, by their name in `{scratch}`.
    #[serde(default)]
    pub prepares: BTreeMap<String, Prepared>,
    /// It runs on Forge's copies of its files (`true`), and what they hide.
    pub copies: Option<Copies>,
    /// Output that says the machine or the project is not ready for it.
    #[serde(default)]
    pub not_ready: Vec<NotReady>,
    /// How its output becomes findings (06.75); without it, its exit status alone says whether it passed, or pack code
    /// is given its output (06.51).
    #[serde(skip)]
    pub findings: Option<Arc<Findings>>,
    /// The same, as the file writes it.
    #[serde(rename = "findings")]
    pub(crate) findings_of: Option<FindingsOf>,
    /// The form of a line naming a code it fixed (its group `code`, 06.81).
    pub(crate) fixed: Option<Pattern>,
}

impl Operation {
    /// What its words name.
    fn names(&self) -> impl Iterator<Item = Cow<'_, str>> {
        self.args.values().flatten().flat_map(Word::names)
    }

    /// How many arguments a call fills `{1}`…`{N}` with.
    pub fn params(&self) -> usize {
        self.names().filter_map(|n| n.parse().ok()).max().unwrap_or(0)
    }

    /// Whether a call may have more arguments (`{args}`).
    pub(crate) fn takes_more(&self) -> bool {
        self.names().any(|n| n == "args")
    }

    /// Whether it takes one file (`{file}`).
    pub fn takes_a_file(&self) -> bool {
        self.names().any(|n| n == "file")
    }

    /// Whether it reads files: those it is given, else the rule's (06.71).
    pub fn reads_files(&self) -> bool {
        self.takes_files() || self.copies.is_some() || self.in_each_directory
    }

    /// Whether a call with `args` is given the rule's files: it reads files and its own arguments name none (06.71).
    pub fn reads_the_rules_files(&self, args: &[String]) -> bool {
        self.reads_files() && args.len() <= self.params()
    }

    /// The codes `output` says it fixed (06.81), each once.
    pub fn fixed(&self, output: &str) -> BTreeSet<String> {
        let codes = output.lines().filter_map(|line| self.fixed.as_ref()?.named(line, "code"));
        codes.map(str::to_owned).collect()
    }

    /// Whether it takes files (`{file}`, `{files}`).
    pub fn takes_files(&self) -> bool {
        self.names().any(|n| n == "file" || n == "files")
    }
}

/// How a server of the tool answers an operation (06.155): what it is asked; each diagnostic it gives is read by the
/// operation's `findings`, as one of its command line's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// The server: one of the tool's `language_server.servers`, by name.
    pub by: String,
    /// What it is asked.
    pub ask: ServedAsk,
    /// For a file-by-file ask, the operation of this tool, run from the same directory, whose output lines name
    /// the files a run given none checks (from that directory, or absolute); without it, only a run given files
    /// is served.
    #[schemars(with = "Option<String>")]
    pub files: Option<OpName>,
}

/// What a server is asked for an operation (06.155): an LSP method, whose answer the protocol defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, JsonSchema)]
#[schemars(transform = crate::wire::words)]
pub enum ServedAsk {
    /// Every file's diagnostics: an operation over the whole project, given no files.
    #[serde(rename = "workspace/diagnostic")]
    WorkspaceDiagnostic,
    /// Each file's diagnostics asked of it, the file shown as on disk.
    #[serde(rename = "textDocument/diagnostic")]
    DocumentDiagnostic,
    /// Each file's text as the server formats it.
    #[serde(rename = "textDocument/formatting")]
    Formatting,
}

impl ServedAsk {
    /// Whether it asks file by file.
    pub fn per_file(self) -> bool {
        self != ServedAsk::WorkspaceDiagnostic
    }
}

/// The tool Forge prefers to this one for the same job, and the move to it (05.107).
#[derive(Debug, Clone)]
pub(crate) struct Preferred {
    /// The preferred tool.
    pub(crate) tool: ToolId,
    /// The move.
    pub(crate) guide: Guide,
}

/// How the tool says that its command line is wrong (06.47).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// The exit statuses it ends with.
    #[schemars(length(min = 1))]
    pub exit: Vec<i32>,
    /// What it says then, looked for in its whole output, standard output first: `^` and `$` are the ends of a line, `\A`
    /// the start of the output.
    #[serde(deserialize_with = "of_text")]
    pub pattern: Pattern,
}

/// A pattern read on a whole text ([`Pattern::of_text`]).
fn of_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Pattern, D::Error> {
    Pattern::of_text(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// One of a process's output streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// How a tool's failure reads (`errors`, 06.73): the stream its errors are on, and the lines that say why.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Errors {
    /// The stream its errors are on.
    pub(crate) stream: Stream,
    /// The lines that say why it failed; `None`: that stream's last lines.
    pub(crate) lines: Option<Pattern>,
}

impl Errors {
    /// Why a run failed, read as `errors` says (standard error first without a declaration).
    pub fn failure(errors: Option<&Errors>, stdout: &str, stderr: &str) -> String {
        let (on, other) = match errors.map(|e| e.stream) {
            Some(Stream::Stdout) => (stdout, stderr),
            Some(Stream::Stderr) | None => (stderr, stdout),
        };
        let declared = errors.and_then(|e| e.lines.as_ref()).map(|p| move |l: &str| p.is_match(l));
        forge_core::failure::reason(on, other, declared.as_ref().map(|f| f as &dyn Fn(&str) -> bool))
    }
}

/// A tool (spec 06).
#[derive(Debug, Clone)]
pub struct Tool {
    /// Its id.
    pub id: ToolId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what it does.
    pub description: String,
    /// How notes name it: its label, the id when absent.
    pub label: String,
    /// Its sources, in order, never empty.
    pub sources: Vec<Source>,
    /// The names of its executable, in the order they are looked for.
    pub programs: Vec<String>,
    /// The tools that can run it (`node`), any when empty: no environment that runs on another launches it (06.21).
    pub runs_on: Vec<ToolId>,
    /// Its package.
    pub package: Option<PackageOf>,
    /// Its substitutes, in order.
    pub substitutes: Vec<Substitute>,
    /// How its version is read.
    pub version: VersionRead,
    /// The releases its file covers; `None`: Forge does not drive it.
    pub releases: Option<Releases>,
    /// Its operations.
    pub operations: BTreeMap<OpName, Operation>,
    /// How it says that its command line is wrong; `None`: no output of it says so.
    pub usage: Option<Usage>,
    /// How its failure reads (`errors`, 06.73); `None` only for a tool without operations.
    pub errors: Option<Errors>,
    /// The variables every invocation is launched with (`env`, 06.44).
    pub env: BTreeMap<String, String>,
    /// Its diagnostic codes.
    pub codes: Codes,
    /// Where the project configures it and how Forge's settings reach it; `None`: configured wherever it runs
    /// (06.58). The newest release's, where it changes between releases.
    pub config: Option<Config>,
    /// Its config, by release (06.159).
    pub(crate) configs: ByRelease<Config>,
    /// Its audit; `None`: not auditable.
    pub audit: Option<Audit>,
    /// Forge's pin, if any (bundled tools only).
    pub pin: Option<Pin>,
    /// Its language server, which the type service runs (bundled tools only).
    pub language_server: Option<LanguageServer>,
    /// The MCP server it is (bundled tools only).
    pub mcp: Option<Mcp>,
    /// Values it takes from other tools' operations, by name (06.151).
    pub values: BTreeMap<String, FromTool>,
    /// The dependencies (a language) it requires, each with its versions (`requires`, 06.158).
    pub requires: Vec<PackageOf>,
    /// The tool Forge prefers to it for the same job (05.107).
    pub(crate) preferred: Option<Preferred>,
}

impl Tool {
    /// Why a run of it failed, as its output says (06.73).
    pub fn failure(&self, stdout: &str, stderr: &str) -> String {
        Errors::failure(self.errors.as_ref(), stdout, stderr)
    }

    /// Whether a running server answers its operation `op` (06.155).
    pub fn is_served(&self, op: &str) -> bool {
        self.operations.get(op).is_some_and(|o| o.served.is_some())
    }

    /// Its language server with the slot of the type service it runs in (06.155): its language's when it has code (the
    /// language's code questions go to it), else its own.
    pub fn type_server(&self) -> Option<(&str, &LanguageServer)> {
        let serves = self.language_server.as_ref()?;
        let coded = serves.servers.iter().any(|s| s.code.is_some());
        Some((if coded { serves.language.as_str() } else { self.id.as_str() }, serves))
    }

    /// Whether its templates name a value of its unit as `name` (06.150): its environment's, or one of its `values`.
    pub fn is_value(&self, name: &str) -> bool {
        name.starts_with(ENVIRONMENT_VALUE) || self.values.contains_key(name)
    }

    /// What its message says of a module that is not installed (06.82).
    pub fn uninstalled(&self) -> Option<&Pattern> {
        self.operations.values().find_map(|o| o.findings.as_ref()?.uninstalled.as_ref())
    }

    /// Whether its file covers `release`.
    pub fn covers(&self, release: &Version) -> bool {
        self.releases.as_ref().is_some_and(|r| r.cover(release))
    }

    /// Its configs of older releases (06.159), each with whether the file covers those releases.
    fn older_configs(&self) -> impl Iterator<Item = (bool, &Config)> {
        let covers = self.releases.as_ref().map(|r| &r.covers);
        self.configs.changes().rev().skip(1).filter_map(move |(from, config)| Some((from >= covers, config?)))
    }

    /// The tool as `release` sees it (06.159): with that release's `config`; with its own for one the file does not
    /// cover, or when the release is not known.
    pub fn at_release(&self, release: Option<&Version>) -> Cow<'_, Tool> {
        let config = release.filter(|r| self.covers(r)).and_then(|r| self.configs.at(r));
        match config.filter(|c| self.config.as_ref() != Some(c)) {
            Some(config) => Cow::Owned(Tool { config: Some(config.clone()), ..self.clone() }),
            None => Cow::Borrowed(self),
        }
    }

    /// The tool as each release its file covers sees it (06.159), the newest first.
    pub fn at_each_release(&self) -> impl Iterator<Item = Cow<'_, Tool>> {
        let older = self.older_configs().filter(|(covered, _)| *covered);
        let older = older.map(|(_, c)| Cow::Owned(Tool { config: Some(c.clone()), ..self.clone() }));
        std::iter::once(Cow::Borrowed(self)).chain(older)
    }

    /// The config files of the releases before those its file covers (06.159).
    pub fn before(&self) -> impl Iterator<Item = &Location> {
        self.older_configs().filter(|(covered, _)| !covered).flat_map(|(_, c)| &c.files)
    }

    /// The releases its file covers.
    pub fn span(&self) -> Option<Span> {
        self.releases.as_ref().map(Releases::span)
    }

    /// The oldest release its file covers.
    pub fn oldest(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.covers)
    }

    /// Whether a version its file does not cover is another program: the tool is not there (06.28).
    pub fn absent_when_not_covered(&self) -> bool {
        self.releases.as_ref().is_some_and(|r| r.not_covered.is_some())
    }

    /// The newest release the tool file has been proven on.
    pub fn tested(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.tested)
    }

    /// Whether its sources take Forge's pin (a `pinned` entry, 06.24): the one answer to "is it pinned".
    pub fn is_pinned(&self) -> bool {
        self.pin.is_some() && self.sources.contains(&Source::Pinned)
    }

    /// The package a project has its own copy of the tool by (06.158): the one whose version says which release a unit
    /// runs. None where Forge never runs the project's copy (no `project` entry).
    pub fn projects_package(&self) -> Option<&PackageOf> {
        self.package.as_ref().filter(|_| self.sources.contains(&Source::Project))
    }

    /// Whether Forge drives it (it has `releases`), or only finds and reports it.
    pub fn is_driven(&self) -> bool {
        self.releases.is_some()
    }

    /// Its include setup (spec 05 "Include setup"): `<pack id of the tool>/tools/<tool>`, for a pack's tool whose
    /// tool file says how Forge writes in its config (06.61).
    pub fn include_setup(&self) -> Option<crate::ids::SetupId> {
        let pack = self.provenance.owner.pack()?;
        self.config.as_ref().filter(|c| c.is_written())?;
        crate::ids::SetupId::parse(&format!("{pack}/tools/{}", self.id)).ok()
    }

    /// Where its config says which codes it selects (06.167).
    pub fn selects_codes(&self) -> Option<&CodeAt> {
        self.code_at().iter().find(|c| !c.selected_by.is_empty())
    }

    /// The key paths, relative to the tool's settings, where codes are switched on or given options, or that replace
    /// those (`config.codes`), each cut before its first placeholder: `settings` never writes under one (04.46).
    pub(crate) fn code_keys(&self) -> Vec<Segments> {
        let mut out: Vec<Segments> = self.code_at().iter().flat_map(CodeAt::keys).collect();
        out.sort();
        out.dedup();
        out
    }

    /// `config.codes`: where its codes sit in its config.
    pub(crate) fn code_at(&self) -> &[CodeAt] {
        self.config.as_ref().map(|c| c.codes.as_slice()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Commands and data

/// A command model: what the guard knows about a command line beyond the shell (spec 06).
#[derive(Debug, Clone)]
pub struct CommandModel {
    /// Its id (the command name).
    pub id: CommandId,
    /// Where it was read.
    pub provenance: Provenance,
    /// The model; its ecosystem is checked to exist.
    pub(crate) model: Saved<crate::model::command::Command>,
}

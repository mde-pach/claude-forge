//! What items stand on: file roles (spec 03), tools (spec 06), command models (spec 06, read by the guard), and
//! pack data (spec 02).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::GlobTemplate;
use forge_core::json_template::JsonTemplate;
use forge_core::keypath::Segments;
use forge_core::template::Template;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::hook::Saved;
use crate::ids::{CommandId, EcosystemId, OpName, RoleName, ToolId};
use crate::model::Provenance;
use crate::model::condition::{Condition, Run};
use crate::model::holes::holes;
use crate::model::tool_audit::{Audit, CodePointer};
use crate::model::tool_config::Config;
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_ops::{ValueHole, Word};
use crate::model::tool_provision::Provision;
use crate::model::tool_reader::Reader;
use crate::model::tool_release::{ByRelease, Codes, Guide, Releases};
use crate::model::tool_serve::TypesServe;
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
    /// Not source (no `sources` atom matches it).
    NonSource,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSpec {
    /// The project's environments.
    Project {
        /// Whether, where the unit declares the tool's package and finds nothing here, the resolution says so (06.20).
        declared: bool,
        /// The runtime that launches it (`node`), if any.
        runtime: Option<String>,
    },
    /// Forge's pin (`provision`).
    Pinned,
    /// The search path.
    Path {
        /// The executable names looked for.
        names: Vec<String>,
    },
}

/// Values a tool takes from another tool's operation (spec 06 `provided`, 06.151).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Provided {
    /// The operation that gives them.
    pub from: ProvidedFrom,
    /// How its output splits into items.
    pub each: Each,
    /// The files whose identities keep the answer across runs (filled as templates).
    #[serde(default)]
    pub kept_by: Vec<GlobTemplate<ValueHole>>,
}

/// The operation a provided value comes from.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProvidedFrom {
    /// The tool.
    #[schemars(with = "String")]
    pub tool: ToolId,
    /// Its operation.
    #[schemars(with = "String")]
    pub op: OpName,
    /// The operation's arguments (filled as templates).
    #[serde(default)]
    pub args: Vec<Template<ValueHole>>,
}

/// How a provider's output splits into items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Each {
    /// Each non-empty line.
    Line,
    /// The whole output, trimmed.
    Whole,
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
    /// How its output is read (06.70); without it, by the tool's `diagnostics` (06.80).
    pub read: Option<Reader>,
    /// How a running server answers it instead of its command line (06.155).
    pub served: Option<Served>,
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
    pub(crate) fn takes_a_file(&self) -> bool {
        self.names().any(|n| n == "file")
    }

    /// Whether it takes files (`{file}`, `{files}`).
    pub fn takes_files(&self) -> bool {
        self.names().any(|n| n == "file" || n == "files")
    }
}

holes! {
    /// What the line, or the JSON object, of a diagnostic a server gives names.
    DiagnosticHole {
        /// Its file, from the run's directory.
        Path,
        /// Its line, from 1.
        Line,
        /// Its column, from 1.
        Column,
        /// Its level (`levels`).
        Level,
        /// Its code.
        Code,
        /// Its message's first line.
        Message,
    }
    /// What the JSON object of a file a server was asked about names.
    ServedFileHole {
        /// The file, from the run's directory.
        Path,
        /// Its diagnostics.
        Diagnostics,
    }
}

/// How a server of the tool answers an operation (06.155): what it is asked, and each diagnostic it gives as a line
/// of the command line's output, which the operation's reader reads as it reads that output.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// The server: one of `serve.types.servers`, by name.
    pub by: String,
    /// What it is asked.
    pub ask: ServedAsk,
    /// For a file-by-file ask, the operation of this tool, run from the same directory, whose output lines name
    /// the files a run given none checks (from that directory, or absolute); without it, only a run given files
    /// is served.
    #[schemars(with = "Option<String>")]
    pub files: Option<OpName>,
    /// A diagnostic's line; for `textDocument/formatting`, the line of a file the server would reformat, which names
    /// only its `{path}`. Absent: `json` writes the output, or a formatting operation gives the text (one reading stdin) or
    /// writes the files.
    pub line: Option<Template<DiagnosticHole>>,
    /// For a command line that prints JSON: the output is a list of one `file` per file asked.
    #[serde(default)]
    pub json: Option<ServedJson>,
    /// The `{level}` of each LSP severity (`"1"` error to `"4"` hint; `"*"`: any other).
    #[serde(default)]
    pub levels: BTreeMap<String, String>,
    /// The levels a diagnostic of which makes the run exit 1, as the command line does; else it exits 0.
    #[serde(default)]
    pub fails: Vec<String>,
}

/// The JSON a served operation's output is (06.155): a list of one `file` per file, each the template of the file
/// (`{path}`), where a list item `"{diagnostics}"` is its diagnostics, each the template `diagnostic` (`line`'s
/// placeholders). A string that is only one placeholder whose value is a whole number is that number.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServedJson {
    /// One file's object; absent, the output is the list of every file's diagnostics.
    #[serde(default)]
    pub file: Option<JsonTemplate<ServedFileHole>>,
    /// One diagnostic's object.
    pub diagnostic: JsonTemplate<DiagnosticHole>,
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

/// Where a rule's `tool` enforcement writes into the tool's config (04.43, 04.127, 06.145, 06.146).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CodePlaces {
    /// Whether it declares where codes are switched on: `audit.effective.at`; else a rule cannot write them.
    pub(crate) codes: bool,
    /// Whether it declares where a code's options go (an `audit.effective.at` entry's `options`); else a rule
    /// cannot write them.
    pub(crate) options: bool,
}

/// A tool's usage error signature.
#[derive(Debug, Clone)]
pub enum Usage {
    /// Not declared: Forge's default reading applies.
    Default,
    /// `usage: null`: the tool has none.
    None,
    /// Exit codes and a pattern.
    Signature {
        /// Exit codes.
        exit: Vec<i32>,
        /// The output pattern.
        pattern: Pattern,
    },
}

/// A dependency a tool needs from a version (`needs`, 06.158): the project's language, as its ecosystem declares it.
#[derive(Debug, Clone)]
pub struct Need {
    /// Its ecosystem.
    pub ecosystem: EcosystemId,
    /// Its name.
    pub name: String,
    /// The first version the tool works with.
    pub from: Version,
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
#[derive(Debug, Clone)]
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
    /// Its label; the id when absent.
    pub label: String,
    /// Its sources, in order, never empty.
    pub sources: Vec<SourceSpec>,
    /// Its package per ecosystem.
    pub packages: BTreeMap<EcosystemId, String>,
    /// Its substitutes, in order.
    pub substitutes: Vec<Substitute>,
    /// How its version is read.
    pub version: VersionRead,
    /// The releases its file covers; `None`: Forge does not drive it.
    pub releases: Option<Releases>,
    /// Its operations.
    pub operations: BTreeMap<OpName, Operation>,
    /// Its usage error signature.
    pub usage: Usage,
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
    /// How its plain output names files and summaries.
    pub diagnostics: Diagnostics,
    /// Forge's pin, if any (bundled tools only).
    pub provision: Option<Provision>,
    /// What Forge serves from it (types, LSP, MCP), as validated; `None`: nothing (bundled tools only).
    pub serve: Option<crate::model::tool_serve::Serve>,
    /// Values it takes from other tools' operations, by name (06.151).
    pub provided: BTreeMap<String, Provided>,
    /// The dependencies (a language) it needs, each from a version (`needs`, 06.158).
    pub needs: Vec<Need>,
    /// The tool Forge prefers to it for the same job (05.107).
    pub(crate) preferred: Option<Preferred>,
    /// The `type-service` code serving types (`serve.types.code`).
    pub type_service: Option<crate::model::code::CodeRef<crate::model::code::kind::TypeService>>,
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

    /// Its type service with the slot its server runs in (06.155): its language's when its `serve.types` has code (the
    /// language's code questions go to it), else its own.
    pub fn type_server(&self) -> Option<(&str, &TypesServe)> {
        let types = self.serve.as_ref()?.types.as_ref()?;
        Some((if self.type_service.is_some() { types.language.as_str() } else { self.id.as_str() }, types))
    }

    /// Whether its templates name a value of its unit as `name` (06.150): its environment's, or a provided one.
    pub fn is_value(&self, name: &str) -> bool {
        name.starts_with(ENVIRONMENT_VALUE) || self.provided.contains_key(name)
    }

    /// The reader of its operation `op` (06.70).
    pub fn reader(&self, op: &str) -> Option<&Reader> {
        self.operations.get(op)?.read.as_ref()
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
    pub fn before(&self) -> impl Iterator<Item = &crate::model::tool_config::Location> {
        self.older_configs().filter(|(covered, _)| !covered).flat_map(|(_, c)| &c.locations)
    }

    /// The oldest release its file covers.
    pub fn oldest(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.covers)
    }

    /// The newest release the tool file has been proven on.
    pub fn tested(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.tested)
    }

    /// Whether its sources take Forge's pin (a `pinned` entry, 06.24): the one answer to "is it pinned".
    pub fn is_pinned(&self) -> bool {
        self.provision.is_some() && self.sources.iter().any(|s| matches!(s, SourceSpec::Pinned))
    }

    /// Whether Forge drives it (it has `releases`), or only finds and reports it.
    pub fn is_driven(&self) -> bool {
        self.releases.is_some()
    }

    /// Its include setup (spec 05 "Include setup"): `<pack id of the tool>/tools/<tool>`, for a pack's tool whose
    /// tool file declares Forge's layer (`config.layering`).
    pub fn include_setup(&self) -> Option<crate::ids::SetupId> {
        let pack = self.provenance.owner.pack()?;
        self.config.as_ref()?.layering.as_ref()?;
        crate::ids::SetupId::parse(&format!("{pack}/tools/{}", self.id)).ok()
    }

    /// Where a rule's codes and their options go in its config: both read from `audit.effective.at`.
    pub(crate) fn code_places(&self) -> CodePlaces {
        let at = self.code_at();
        CodePlaces { codes: !at.is_empty(), options: at.iter().any(|c| c.options.is_some()) }
    }

    /// The key paths, relative to the tool's table, where codes are switched on or given options (the pointers and
    /// `options` of `audit.effective.at`, both sides of `config.replaces`), each cut before its first placeholder or
    /// `-`: `settings` never writes under one (04.46).
    pub(crate) fn code_keys(&self) -> Vec<Segments> {
        let at = self.code_at().iter().flat_map(|c| c.pointers.iter().chain(&c.options));
        let mut out: Vec<Segments> = at.map(CodePointer::fixed).collect();
        if let Some(c) = &self.config {
            out.extend(c.replaces.iter().flat_map(|(k, v)| [k.clone(), v.clone()]));
        }
        out.retain(|k| !k.is_empty());
        out.sort();
        out.dedup();
        out
    }

    /// `audit.effective.at`: where its codes sit in its config.
    fn code_at(&self) -> &[crate::model::tool_audit::CodeAt] {
        self.audit.as_ref().and_then(|a| a.effective.as_ref()).map(|e| e.at.as_slice()).unwrap_or_default()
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
    /// The model; its facts are checked to exist.
    pub(crate) model: Saved<crate::model::command::Command>,
}

//! What items stand on: file roles (spec 03), tools (spec 06), command models (spec 06, read by the guard), and
//! pack data (spec 02).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::GlobTemplate;
use forge_core::json_template::JsonTemplate;
use forge_core::keypath::Segments;
use forge_core::template::Template;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::hook::Saved;
use crate::ids::{CommandId, DataName, EcosystemId, OpName, RoleName, ToolId};
use crate::model::Provenance;
use crate::model::condition::{Condition, Run};
use crate::model::holes::holes;
use crate::model::tool_audit::{Audit, CodePointer};
use crate::model::tool_config::Config;
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_ops::{ValueHole, Word};
use crate::model::tool_provision::Provision;
use crate::model::tool_reader::Reader;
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

/// The files an operation takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum OpFiles {
    /// None.
    #[default]
    None,
    /// One.
    One,
    /// Many.
    Many,
}

/// A declared operation (spec 06 `operations`).
#[expect(clippy::struct_excessive_bools, reason = "one field per flag of the tool file (06 Formats)")]
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Operation {
    /// Its declared parameter count.
    pub params: u32,
    /// Whether more arguments may follow.
    pub rest: bool,
    /// The files it takes.
    pub(crate) files: OpFiles,
    /// Whether it reads standard input (`stdin: true`); never read as a usage error (06.48).
    pub stdin: bool,
    /// Whether its template takes the base (`{base}`).
    pub(crate) base: bool,
    /// It formats bytes: reads them on standard input, prints them formatted, `{file}` naming their path (06.148).
    #[serde(deserialize_with = "crate::wire::marker")]
    #[schemars(with = "Option<crate::wire::True>")]
    pub formats: bool,
    /// How a running server answers it instead of its command line (06.155).
    pub served: Option<Served>,
}

impl Operation {
    /// Whether it takes files (`{file}`, `{files}`).
    pub fn takes_files(&self) -> bool {
        self.files != OpFiles::None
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

/// A version range of a tool, with its operations' templates.
#[derive(Debug, Clone)]
pub struct VersionSpan {
    /// The first version.
    pub from: Version,
    /// The first version past it; `None`: open.
    pub to: Option<Version>,
    /// The changelog it was taken from.
    pub source: String,
    /// Each operation's words on this span; `None`: it cannot do it.
    pub ops: BTreeMap<OpName, Option<Vec<Word>>>,
    /// Its `config`, when it differs from the tool's (06.159).
    pub(crate) config: Option<crate::model::tool_config::Config>,
    /// The move from this span to the last one, which Forge prefers (05.107).
    pub(crate) migration: Option<Guide>,
}

/// What the agent needs to move a project to what Forge prefers (05.107): written from the official migration
/// documentation, which `sources` names.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    /// The move, step by step: what changes, how the old settings map to the new, what has no equivalent.
    #[schemars(length(min = 1))]
    pub(crate) guide: String,
    /// The official documentation it is written from (URLs).
    #[schemars(length(min = 1))]
    pub(crate) sources: Vec<String>,
}

/// The tool Forge prefers to this one for the same job, and the move to it (05.107).
#[derive(Debug, Clone)]
pub(crate) struct Preferred {
    /// The preferred tool.
    pub(crate) tool: ToolId,
    /// The move.
    pub(crate) guide: Guide,
}

/// The config files of the releases before a tool's first range (06.159): found, they are the project's config,
/// which Forge does not attach to.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Before {
    /// Where the change of config files was read (a migration guide).
    #[schemars(length(min = 1))]
    pub source: String,
    /// The config files, in the old releases' search order.
    #[schemars(length(min = 1))]
    pub(crate) locations: Vec<crate::model::tool_config::Location>,
    /// The move from these releases to the first range (05.107).
    pub(crate) migration: Option<Guide>,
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

/// A tool's verified versions.
#[derive(Debug, Clone)]
pub struct Versions {
    /// The version the pack was verified against.
    pub(crate) verified: Version,
    /// The spans, in order.
    pub spans: Vec<VersionSpan>,
    /// The config files of the releases before the first span.
    pub(crate) before: Option<Before>,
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

/// A diagnostic renamed across versions.
#[derive(Debug, Clone)]
pub struct Rename {
    /// The current code.
    pub code: String,
    /// Since when.
    pub since: Version,
    /// Its earlier names.
    pub earlier: Vec<String>,
}

/// A tool's diagnostic codes.
#[derive(Debug, Clone, Default)]
pub struct Codes {
    /// The version each code appeared in.
    pub since: BTreeMap<String, Version>,
    /// Renames.
    pub renames: Vec<Rename>,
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
    /// Its verified versions; `None`: unversioned.
    pub versions: Option<Versions>,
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
    /// (06.58).
    pub config: Option<Config>,
    /// Its audit; `None`: not auditable.
    pub audit: Option<Audit>,
    /// Its readers, by operation.
    pub readers: BTreeMap<OpName, Reader>,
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

    /// The span covering `version`, if any.
    pub fn span(&self, version: &Version) -> Option<&VersionSpan> {
        let v = self.versions.as_ref()?;
        v.spans.iter().find(|s| *version >= s.from && s.to.as_ref().is_none_or(|t| version < t))
    }

    /// The tool as `release` sees it (06.159): the `config` of the span covering it, when that span gives one; the
    /// tool's own for any other release, or when the release is not known.
    pub fn at_release(&self, release: Option<&Version>) -> std::borrow::Cow<'_, Tool> {
        match release.and_then(|r| self.span(r)).and_then(|s| s.config.as_ref()) {
            Some(config) => std::borrow::Cow::Owned(Tool { config: Some(config.clone()), ..self.clone() }),
            None => std::borrow::Cow::Borrowed(self),
        }
    }

    /// The tool as each release it describes sees it (06.159): as its own `config`, then as each range giving one.
    pub fn at_each_release(&self) -> impl Iterator<Item = std::borrow::Cow<'_, Tool>> {
        let spans = self.versions.iter().flat_map(|v| v.spans.iter());
        std::iter::once(std::borrow::Cow::Borrowed(self)).chain(spans.filter_map(|s| {
            let config = s.config.as_ref()?;
            Some(std::borrow::Cow::Owned(Tool { config: Some(config.clone()), ..self.clone() }))
        }))
    }

    /// The config files of the releases before its first range (06.159).
    pub fn before(&self) -> &[crate::model::tool_config::Location] {
        self.versions.as_ref().and_then(|v| v.before.as_ref()).map_or(&[], |b| b.locations.as_slice())
    }

    /// The oldest release a range covers.
    pub fn oldest(&self) -> Option<&Version> {
        self.versions.as_ref().and_then(|v| v.spans.first()).map(|s| &s.from)
    }

    /// The newest release the tool file has been proven on.
    pub fn verified(&self) -> Option<&Version> {
        self.versions.as_ref().map(|v| &v.verified)
    }

    /// Whether its sources take Forge's pin (a `pinned` entry, 06.24): the one answer to "is it pinned".
    pub fn is_pinned(&self) -> bool {
        self.provision.is_some() && self.sources.iter().any(|s| matches!(s, SourceSpec::Pinned))
    }

    /// Whether Forge drives it (it has `versions`), or only finds and reports it.
    pub fn is_driven(&self) -> bool {
        self.versions.is_some()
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

/// One data name's merged value (02.37, 02.31): top-level keys from every pack, project keys overriding.
#[derive(Debug, Clone)]
pub struct Data {
    /// The name.
    pub name: DataName,
    /// The merged entries, by key.
    pub entries: BTreeMap<String, Value>,
}

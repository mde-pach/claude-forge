//! [`ToolSpec`]: one tool of the Catalog with every section given its meaning, once (PLAN §6 rule 1). The Catalog
//! keeps the sections only one consumer interprets (version reading, launch, config, audit, readers, diagnostics,
//! provision) as schema-validated JSON; this module is that consumer. [`ToolSpecs`] holds every tool of a Catalog,
//! by id, as a plain value (no global cache).

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_core::version::Version;
use forge_packs::Catalog;
use forge_packs::ids::{OpName, ToolId};
use forge_packs::model::Section;
use forge_packs::model::support::{OpFiles, Rest, Tool, VersionSpan};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::audit::AuditSpec;
use crate::config::ConfigSpec;
use crate::provision::Pin;
use crate::read::ReaderSpec;
use crate::read::diagnostics::DiagnosticsSpec;

/// A tool section that does not read as forge-tools understands it, or breaks a rule the loader leaves to the
/// section's consumer (06.33, 06.38).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid tool: {tool}: {section}: {why}")]
pub struct SpecError {
    /// The tool.
    pub tool: ToolId,
    /// The section (`version`, `operations`, `config`, …).
    pub section: &'static str,
    /// What is wrong.
    pub why: String,
}

/// Reads one validated section into its typed form; `None` for an absent section.
pub(crate) fn section<T: DeserializeOwned>(
    tool: &ToolId,
    name: &'static str,
    s: &Section,
) -> Result<Option<T>, SpecError> {
    if s.value().is_null() {
        return Ok(None);
    }
    serde_json::from_value(s.value().clone())
        .map(Some)
        .map_err(|e| SpecError { tool: tool.clone(), section: name, why: e.to_string() })
}

// ---------------------------------------------------------------------------------------------------------------
// Version reading

/// Whether an answer about an executable's version is kept across runs (06.12, 06.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caching {
    /// Kept in `<state>/facts/` while the executable's identity holds.
    AcrossRuns,
    /// Asked once per run (`version.cached: false`).
    PerRun,
}

/// How a tool's version is read (spec 06 `version`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionQuery {
    /// The first `x.y[.z]` the tool prints when run with `args`.
    Output {
        /// The words that print the version.
        args: Vec<String>,
        /// Whether the answer is kept across runs.
        caching: Caching,
    },
    /// The installed package's manifest, found from the executable's real path (06.15).
    Manifest,
}

/// What an uncovered version resolves to (06.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uncovered {
    /// It resolves; every operation call on it is refused with a note.
    Note,
    /// It resolves to `not-covered`.
    Absent,
}

#[derive(Deserialize)]
struct VersionWire {
    from: Option<String>,
    args: Option<Vec<String>>,
    cached: Option<bool>,
    uncovered: Option<String>,
}

/// The `version` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRead {
    /// How it is asked.
    pub query: VersionQuery,
    /// What an uncovered version gives.
    pub uncovered: Uncovered,
}

impl VersionRead {
    fn parse(tool: &ToolId, s: &Section) -> Result<VersionRead, SpecError> {
        let w: Option<VersionWire> = section(tool, "version", s)?;
        let (from, args, cached, uncovered) = match w {
            Some(w) => (w.from, w.args, w.cached, w.uncovered),
            None => (None, None, None, None),
        };
        let query = match from.as_deref() {
            Some("manifest") => VersionQuery::Manifest,
            _ => VersionQuery::Output {
                args: args.unwrap_or_else(|| vec!["--version".to_owned()]),
                caching: if cached == Some(false) { Caching::PerRun } else { Caching::AcrossRuns },
            },
        };
        let uncovered = if uncovered.as_deref() == Some("absent") { Uncovered::Absent } else { Uncovered::Note };
        Ok(VersionRead { query, uncovered })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Operations

/// Where an operation reads its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    /// Its arguments (files named on the command line).
    Args,
    /// Standard input (`stdin: true`); never read as a usage error (06.48).
    Stdin,
}

/// Whether an operation takes the change's base copy (`{base}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseUse {
    /// It does not.
    Without,
    /// It does, and runs only on a change.
    Takes,
}

/// Who chooses the files an operation checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChoice {
    /// Forge gives them (`{file}`, `{files}`), or none.
    Forge,
    /// The tool selects the change's files itself (`selects_files: true`, 04.129).
    Tool,
}

/// What the type service answers for an operation (`settle`, 06.130).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Settle {
    /// The files it settles.
    pub files: Vec<String>,
    /// Changed files that make the tool run whole instead.
    pub whole: Vec<String>,
    /// How each diagnostic is printed (`{path}`, `{line}`, `{column}`, `{code}`, `{message}`).
    pub line: String,
}

/// Who answers an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settler {
    /// The tool, always.
    Tool,
    /// The running type service when it can (06.130), else the tool.
    TypeService(Settle),
}

#[derive(Deserialize)]
struct OpOptions {
    stdin: Option<bool>,
    base: Option<bool>,
    settled_by: Option<String>,
    settle: Option<Settle>,
    selects_files: Option<bool>,
}

/// An operation declaration (06.38): its parameters, given once for every range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpSpec {
    /// The number of positional placeholders `{1}`…`{N}`.
    pub params: u32,
    /// Whether the caller's remaining arguments are taken (`{args}`, or appended).
    pub rest: Rest,
    /// The files it takes (`{file}`, `{files}`).
    pub files: OpFiles,
    /// Where it reads its input.
    pub input: InputMode,
    /// Whether it takes `{base}`.
    pub base: BaseUse,
    /// Who chooses its files.
    pub choice: FileChoice,
    /// Who answers it.
    pub settler: Settler,
}

/// The placeholders an operation template may hold beyond the reader's own (06.38).
pub const OP_PLACEHOLDERS: &[&str] = &["args", "file", "files", "base"];

/// The names a reader declares for its template (`{config}` and the other `writes`, `{report}`, `{scratch}`,
/// `{cache}`, `{dir}`).
pub const READER_PLACEHOLDERS: &[&str] = &["report", "scratch", "cache", "dir"];

fn is_param(name: &str) -> Option<u32> {
    name.parse::<u32>().ok().filter(|n| *n >= 1)
}

// ---------------------------------------------------------------------------------------------------------------
// Launch

#[derive(Deserialize, Default)]
struct LaunchWire {
    direct: Option<DirectWire>,
    env: Option<BTreeMap<String, String>>,
    unset: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct DirectWire {
    subcommands: Vec<String>,
}

/// Which uses of the command count as running the driven tool (`direct`, 04.75).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Direct {
    /// Every use.
    Every,
    /// Only these subcommands.
    Subcommands(Vec<String>),
}

/// How every invocation of the tool is launched (06.44).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// Variables set.
    pub env: Vec<(String, String)>,
    /// Variables removed.
    pub unset: Vec<String>,
    /// Which uses count as running it.
    pub direct: Direct,
}

// ---------------------------------------------------------------------------------------------------------------
// The spec

/// One tool, every section typed.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    /// The Catalog's tool: id, label, sources, packages, substitutes, versions, usage, codes, provenance.
    pub tool: Tool,
    /// How its version is read.
    pub version: VersionRead,
    /// Its operations.
    pub ops: BTreeMap<OpName, OpSpec>,
    /// How it is launched.
    pub launch: Launch,
    /// Where the project configures it and how Forge's settings reach it; `None`: configured wherever it runs
    /// (06.58).
    pub config: Option<ConfigSpec>,
    /// How a rule's tool enforcement is audited.
    pub audit: Option<AuditSpec>,
    /// Its readers, by operation.
    pub readers: BTreeMap<OpName, ReaderSpec>,
    /// How its plain output names files and summaries.
    pub diagnostics: DiagnosticsSpec,
    /// Forge's pin, when a bundled pack provisions it.
    pub pin: Option<Pin>,
}

impl ToolSpec {
    /// Gives every section of `tool` its meaning, and checks what its load leaves to this consumer: the range
    /// layout (06.33) and the template placeholders against the operation declarations (06.38).
    pub fn from_tool(tool: &Tool) -> Result<ToolSpec, SpecError> {
        let id = &tool.id;
        let err = |section: &'static str, why: String| SpecError { tool: id.clone(), section, why };
        let version = VersionRead::parse(id, &tool.version)?;
        let mut ops = BTreeMap::new();
        for (name, op) in &tool.operations {
            let o: OpOptions = serde_json::from_value(op.options.value().clone())
                .map_err(|e| err("operations", format!("{name}: {e}")))?;
            let settler = match (o.settled_by.as_deref(), o.settle) {
                (Some(_), Some(s)) => Settler::TypeService(s),
                (Some(_), None) => return Err(err("operations", format!("{name}: settled_by needs settle"))),
                (None, _) => Settler::Tool,
            };
            ops.insert(
                name.clone(),
                OpSpec {
                    params: op.params,
                    rest: op.rest,
                    files: op.files,
                    input: if o.stdin == Some(true) { InputMode::Stdin } else { InputMode::Args },
                    base: if o.base == Some(true) { BaseUse::Takes } else { BaseUse::Without },
                    choice: if o.selects_files == Some(true) { FileChoice::Tool } else { FileChoice::Forge },
                    settler,
                },
            );
        }
        if let Some(v) = &tool.versions {
            check_ranges(id, &v.spans, &ops)?;
        }
        let lw: LaunchWire = section(id, "launch", &tool.launch)?.unwrap_or_default();
        let launch = Launch {
            env: lw.env.unwrap_or_default().into_iter().collect(),
            unset: lw.unset.unwrap_or_default(),
            direct: match lw.direct {
                Some(d) => Direct::Subcommands(d.subcommands),
                None => Direct::Every,
            },
        };
        let config = ConfigSpec::parse(id, &tool.config)?;
        let audit = match &tool.audit {
            Some(s) => AuditSpec::parse(id, s)?,
            None => None,
        };
        let mut readers = BTreeMap::new();
        for (name, r) in &tool.readers {
            let op = OpName::parse(name).map_err(|e| err("read", e.to_string()))?;
            if !ops.contains_key(&op) {
                return Err(err("read", format!("{name} is not a declared operation")));
            }
            readers.insert(op, ReaderSpec::parse(id, r)?);
        }
        let diagnostics = DiagnosticsSpec::parse(id, &tool.diagnostics)?;
        let pin = match &tool.provision {
            Some(p) => Some(Pin::parse(id, p)?),
            None => None,
        };
        Ok(ToolSpec { tool: tool.clone(), version, ops, launch, config, audit, readers, diagnostics, pin })
    }

    /// Its id.
    pub fn id(&self) -> &ToolId {
        &self.tool.id
    }

    /// The span covering `version`, if any.
    pub fn span(&self, version: &Version) -> Option<&VersionSpan> {
        let v = self.tool.versions.as_ref()?;
        v.spans.iter().find(|s| *version >= s.from && s.to.as_ref().is_none_or(|t| version < t))
    }

    /// The oldest release a range covers.
    pub fn oldest(&self) -> Option<&Version> {
        self.tool.versions.as_ref().and_then(|v| v.spans.first()).map(|s| &s.from)
    }

    /// The newest release the tool file has been proven on.
    pub fn verified(&self) -> Option<&Version> {
        self.tool.versions.as_ref().map(|v| &v.verified)
    }

    /// Whether Forge drives it (it has `versions`), or only finds and reports it.
    pub fn is_driven(&self) -> bool {
        self.tool.versions.is_some()
    }
}

/// 06.33: consecutive, oldest first, no gaps or overlaps, only the last open, a template for every operation.
/// 06.38: a template uses only the placeholders its operation declares, and every declared one.
fn check_ranges(id: &ToolId, spans: &[VersionSpan], ops: &BTreeMap<OpName, OpSpec>) -> Result<(), SpecError> {
    let err = |why: String| SpecError { tool: id.clone(), section: "versions", why };
    for (i, s) in spans.iter().enumerate() {
        let last = i + 1 == spans.len();
        match (&s.to, last) {
            (None, false) => return Err(err(format!("range {} is open but not last", s.from))),
            (Some(to), _) if *to <= s.from => return Err(err(format!("range {} ends before it starts", s.from))),
            _ => {}
        }
        if let (Some(to), Some(next)) = (&s.to, spans.get(i + 1))
            && *to != next.from
        {
            return Err(err(format!("range {} ends at {to}, the next starts at {}", s.from, next.from)));
        }
        for (name, decl) in ops {
            let Some(words) = s.ops.get(name) else {
                return Err(err(format!("range {} gives no template for {name}", s.from)));
            };
            let Some(words) = words else { continue };
            check_template(words, decl).map_err(|why| err(format!("range {} {name}: {why}", s.from)))?;
        }
    }
    Ok(())
}

fn check_template(words: &[String], decl: &OpSpec) -> Result<(), String> {
    let used: Vec<&str> = words.iter().flat_map(|w| crate::ops::placeholders(w)).collect();
    for name in &used {
        let declared = match *name {
            "args" => decl.rest == Rest::Allowed,
            "file" => decl.files == OpFiles::One,
            "files" => decl.files == OpFiles::Many,
            "base" => decl.base == BaseUse::Takes,
            n => match is_param(n) {
                Some(k) => k <= decl.params,
                // A reader's placeholder ({config}, {report}, …) is the reader's to declare and fill.
                None => true,
            },
        };
        if !declared {
            return Err(format!("{{{name}}} is not declared"));
        }
    }
    for k in 1..=decl.params {
        if !used.contains(&k.to_string().as_str()) {
            return Err(format!("{{{k}}} is declared but not used"));
        }
    }
    let needs = |n: &str| used.contains(&n);
    if decl.files == OpFiles::One && !needs("file") {
        return Err("{file} is declared but not used".to_owned());
    }
    if decl.files == OpFiles::Many && !needs("files") {
        return Err("{files} is declared but not used".to_owned());
    }
    if decl.base == BaseUse::Takes && !needs("base") {
        return Err("{base} is declared but not used".to_owned());
    }
    Ok(())
}

/// Every tool of a Catalog as a [`ToolSpec`], by id. A value the caller keeps for as long as a command runs.
#[derive(Debug, Clone, Default)]
pub struct ToolSpecs {
    by_id: BTreeMap<ToolId, Arc<ToolSpec>>,
}

impl ToolSpecs {
    /// Every tool of `catalog`; every refused tool is reported, none is dropped silently.
    pub fn from_catalog(catalog: &Catalog) -> Result<ToolSpecs, Vec<SpecError>> {
        ToolSpecs::from_tools(catalog.tools())
    }

    /// The given tools.
    pub fn from_tools<'a>(tools: impl IntoIterator<Item = &'a Tool>) -> Result<ToolSpecs, Vec<SpecError>> {
        let mut by_id = BTreeMap::new();
        let mut errors = Vec::new();
        for t in tools {
            match ToolSpec::from_tool(t) {
                Ok(s) => {
                    by_id.insert(t.id.clone(), Arc::new(s));
                }
                Err(e) => errors.push(e),
            }
        }
        if errors.is_empty() { Ok(ToolSpecs { by_id }) } else { Err(errors) }
    }

    /// A tool.
    pub fn get(&self, id: &ToolId) -> Option<&Arc<ToolSpec>> {
        self.by_id.get(id)
    }

    /// Every tool, by id.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<ToolSpec>> {
        self.by_id.values()
    }

    /// The pinned tool that installs packages of `ecosystem` (`provision.installs.ecosystem`, 06.89).
    pub fn installer(&self, ecosystem: &str) -> Option<&Arc<ToolSpec>> {
        self.by_id
            .values()
            .find(|s| s.pin.as_ref().and_then(|p| p.installs.as_ref()).is_some_and(|i| i.ecosystem == ecosystem))
    }
}

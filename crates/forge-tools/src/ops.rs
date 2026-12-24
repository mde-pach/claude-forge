//! Operations (06.33–06.42, 06.47–06.55): an operation call `{tool, op, args}` bound to a resolved tool's range
//! template, its placeholders filled into words, refusals typed and rendered once, usage errors read the same
//! way for every caller, and tool codes mapped across renames.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_core::world::proc::Invocation;
use forge_packs::ids::OpName;
use forge_packs::model::support::Usage;

use crate::output::ToolOutput;
use crate::read::ArgsFrom;
use crate::resolve::{ResolvedTool, ToolTable, Unavailable};
use crate::run_files::RunFiles;
use crate::runner::{RunFailure, ToolRunner};
use forge_packs::model::support::{Operation, Tool};
use forge_packs::model::tool_ops::{OpHole, Word};

use crate::spec::ToolSpecs;
use crate::unit::UnitView;

/// A reference from an enforcement to a tool's operation, with its arguments (spec 06 "Operation call").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpCall {
    /// The tool, as the rule names it.
    pub tool: ToolId,
    /// The operation.
    pub op: OpName,
    /// The caller's arguments: the first `params` fill `{1}`…`{N}`, the rest `{args}` (06.39).
    pub args: Vec<String>,
}

/// Why an operation call cannot run (spec 06 "Refusal").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The tool is unavailable in the unit.
    Unavailable(Unavailable),
    /// The installed release cannot do the operation (06.35).
    Cannot {
        /// The tool that runs.
        tool: ToolId,
        /// Its version.
        version: Version,
        /// The operation.
        op: OpName,
        /// The first release that can, if any.
        need: Option<Version>,
    },
    /// An expected code the installed release does not have (06.52).
    CodeTooNew {
        /// The tool.
        tool: ToolId,
        /// The code.
        code: String,
        /// The release that has it first.
        since: Version,
        /// The installed release.
        version: Version,
    },
    /// The tool declares no such operation (06.41; normally refused at load).
    NoOperation {
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
    },
}

impl Refusal {
    /// The note kind.
    pub fn note_kind(&self) -> NoteKind {
        match self {
            Refusal::Unavailable(u) => u.note_kind(),
            Refusal::Cannot { .. } | Refusal::CodeTooNew { .. } => NoteKind::NotEnforced,
            Refusal::NoOperation { .. } => NoteKind::ForgeFailure,
        }
    }

    /// The version problem it is, as `forge apply` and `forge status` list it (06.42): its note's text without
    /// `not enforced: `, for a version no tool file covers or a release that cannot do the operation.
    pub fn version_problem(&self) -> Option<String> {
        match self {
            Refusal::Unavailable(u) => u.version_problem(),
            Refusal::Cannot { tool, version, op, need } => Some(match need {
                Some(n) => format!("{tool} {version} cannot {op} (it needs {tool} {n} or later)"),
                None => format!("{tool} {version} cannot {op}"),
            }),
            Refusal::CodeTooNew { .. } | Refusal::NoOperation { .. } => None,
        }
    }

    /// The one note it gives.
    pub fn note(&self) -> Note {
        match self {
            Refusal::Unavailable(u) => u.note(),
            _ => Note::new(self.note_kind(), self.to_string()),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unavailable(u) => u.fmt(f),
            Refusal::Cannot { .. } => write!(f, "not enforced: {}", self.version_problem().unwrap_or_default()),
            Refusal::CodeTooNew { tool, code, since, version } => {
                write!(f, "{code} needs {tool} ≥ {since}; this project has {version}")
            }
            Refusal::NoOperation { tool, op } => {
                write!(f, "invalid rule: {tool} has no operation {op}")
            }
        }
    }
}

/// How long a run of a tool outside a rule run may take when its caller gives no time (06.165): pack code's call
/// outside a rule run, an audit, a setup's operation, a formatter.
pub const OUTSIDE_RUN_TIMEOUT: Duration = Duration::from_secs(300);

/// What one invocation of an operation gets, beyond the call's arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpInputs {
    /// `{file}` (one) or `{files}` (many), repository-relative or absolute, as the reader decided.
    pub files: Vec<String>,
    /// `{base}`: the change's base copy.
    pub base: Option<String>,
    /// The files beside the run: `{scratch}`, `{cache}` in it, `{report}` and the reader's `writes` by name.
    pub run: Option<RunFiles>,
    /// `{state_dir}`: the calling rule's state directory.
    pub state_dir: Option<PathBuf>,
    /// Standard input, for an operation that reads it.
    pub stdin: Option<Vec<u8>>,
    /// The working directory (`{dir}`); Forge's own when `None`.
    pub cwd: Option<PathBuf>,
    /// The timeout: the rule run's (chapter 08), else [`OUTSIDE_RUN_TIMEOUT`] (06.165). A served operation is asked
    /// within it too.
    pub timeout: Duration,
    /// The unit it runs for (repository-relative): a running server answering the operation is asked in it
    /// (06.155).
    pub unit: Option<String>,
    /// Files read as other texts (06.156): only a server can be shown them, so with them the command line never
    /// runs.
    pub overlay: Option<Vec<forge_sdk::types::Overlaid>>,
    /// The reader's copies (`copies.neutralise`): the files given, read with texts replaced.
    pub copies: Option<Copies>,
    /// The configuration file this run is given in place of the unit's layer (08.26), by the tool's
    /// `config.personal.arg`: no running server has it, so the command line runs.
    pub config: Option<PathBuf>,
}

impl Default for OpInputs {
    fn default() -> OpInputs {
        OpInputs {
            files: Vec::new(),
            base: None,
            run: None,
            state_dir: None,
            stdin: None,
            cwd: None,
            timeout: OUTSIDE_RUN_TIMEOUT,
            unit: None,
            overlay: None,
            copies: None,
            config: None,
        }
    }
}

/// The files of a run read with some texts replaced (a reader's `copies.neutralise`): a server answering the
/// operation is shown them so (06.155); its command line runs from `dir`, which holds a copy of each at its path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copies {
    /// Each text and what replaces it.
    pub texts: BTreeMap<String, String>,
    /// Where the copies are written, for the command line.
    pub dir: PathBuf,
}

impl Copies {
    /// The text of `file` with the replacements; `None` when it cannot be read.
    pub(crate) fn text(&self, file: &std::path::Path) -> Option<String> {
        let text = std::fs::read_to_string(file).ok()?;
        Some(self.texts.iter().fold(text, |t, (from, to)| t.replace(from.as_str(), to)))
    }

    /// `inputs` run on copies: each given file written under `dir` (at its path, an absolute one by its name) with
    /// the replacements, and the run made from `dir` (even when no file is given: the tool starts there).
    fn made(&self, inputs: &OpInputs) -> Result<OpInputs, String> {
        // an earlier run's copies are not this run's
        let _ = std::fs::remove_dir_all(&self.dir);
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let from = inputs.cwd.clone().unwrap_or_default();
        let mut files = Vec::new();
        for f in &inputs.files {
            let p = std::path::Path::new(f);
            let at = if p.is_absolute() { PathBuf::from(p.file_name().unwrap_or_default()) } else { p.to_path_buf() };
            let texts = self.texts.iter().map(|(a, b)| (a.as_str(), b.as_str()));
            forge_core::fs::copy_replacing(&from.join(p), &self.dir.join(&at), texts)
                .map_err(|(p, e)| format!("{}: {e}", p.display()))?;
            files.push(at.to_string_lossy().into_owned());
        }
        Ok(OpInputs { files, cwd: Some(self.dir.clone()), copies: None, ..inputs.clone() })
    }
}

/// A usage error: the tool says its command line is wrong, so the tool file does not fit the installed release
/// (06.47). Never a finding.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("skipped: {tool} {version} rejected the command ({words}): {line}")]
pub struct UsageError {
    /// The tool.
    pub tool: ToolId,
    /// Its version.
    pub version: Version,
    /// The command, as `<tool> <words>`.
    pub words: String,
    /// The line that matched `usage.pattern`.
    pub line: String,
}

impl UsageError {
    /// Its `not-enforced` note.
    pub fn note(&self) -> Note {
        Note::new(NoteKind::NotEnforced, self.to_string()).about(&self.tool)
    }
}

/// How one run of an operation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpOutcome {
    /// The tool ran: its output, for a reader or to pass through (06.51).
    Ran(ToolOutput),
    /// The tool rejected its command line.
    Usage(UsageError),
    /// The tool gave no output to read.
    Failed(RunFailure),
    /// It was given other texts for files and no server answered it: the command line cannot read them (06.156). Not a
    /// `Failed`: the tool was not run, and only the comparison with the base is lost.
    Unserved(String),
}

impl OpOutcome {
    /// What a run outside a rule run reads (a setup's operation, an audit, a formatter, a provided value, pack code):
    /// the tool's output, or the note it gives instead (06.47, 06.49, 06.50, 06.156). A rule run reads the outcome
    /// itself: chapter 08 decides there.
    pub fn output(self) -> Result<ToolOutput, Note> {
        match self {
            OpOutcome::Ran(out) => Ok(out),
            OpOutcome::Usage(u) => Err(u.note()),
            OpOutcome::Failed(f) => Err(f.note()),
            OpOutcome::Unserved(why) => Err(unserved_note(&why)),
        }
    }
}

/// The note of a run at a base its server did not answer (06.156): the command line cannot read other texts.
pub fn unserved_note(why: &str) -> Note {
    Note::new(NoteKind::ForgeFailure, format!("not checked at the base: {why}"))
}

/// An operation call bound to the resolved tool and the template of its range: ready to run.
#[derive(Debug, Clone)]
pub struct BoundOp {
    spec: Arc<Tool>,
    resolved: ResolvedTool,
    /// The resolved version: every tool with operations is driven, so it has one.
    version: Version,
    op: OpName,
    decl: Operation,
    template: Vec<Word>,
    args: Vec<String>,
    codes: Codes,
}

/// The codes an operation call names, when its reader takes its arguments as codes (`read.<op>.args: codes`):
/// those arguments are never the tool's words, and the reader keeps only findings of these codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Codes {
    /// The reader keeps every finding.
    Every,
    /// The reader keeps only findings of these codes.
    Only(Vec<String>),
}

impl BoundOp {
    /// Whether a finding of `code` is kept: every one, or one of the call's codes when it names codes.
    pub fn keeps(&self, code: Option<&str>) -> bool {
        match &self.codes {
            Codes::Every => true,
            Codes::Only(codes) => code.is_some_and(|c| codes.iter().any(|k| k == c)),
        }
    }

    /// The tool's spec (after substitution).
    pub fn spec(&self) -> &Tool {
        &self.spec
    }

    /// The resolved tool.
    pub fn resolved(&self) -> &ResolvedTool {
        &self.resolved
    }

    /// The version the operation is bound for.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The operation.
    pub fn op(&self) -> &OpName {
        &self.op
    }

    /// The call's arguments (a reader's codes aside).
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Its declaration.
    pub fn decl(&self) -> &Operation {
        &self.decl
    }

    /// Whether its template names the calling rule's state directory.
    pub fn keeps_state(&self) -> bool {
        self.names(&OpHole::StateDir)
    }

    /// Whether its template names the change's base copies.
    pub fn reads_base(&self) -> bool {
        self.names(&OpHole::Base)
    }

    fn names(&self, hole: &OpHole) -> bool {
        self.template.iter().any(|w| matches!(w, Word::Text(t) if t.holes().any(|h| h == hole)))
    }

    /// The tool's words for this call: the template filled with the call's arguments and `inputs` (06.39), the
    /// personal layer argument appended when a layer applies (06.45).
    pub fn words(&self, inputs: &OpInputs) -> Vec<String> {
        let params = usize::try_from(self.decl.params).unwrap_or(usize::MAX);
        let (positional, rest) = self.args.split_at(params.min(self.args.len()));
        let mut out = Vec::new();
        let mut took_rest = false;
        for w in &self.template {
            match w {
                Word::Args => {
                    out.extend(rest.iter().cloned());
                    took_rest = true;
                }
                Word::Files => out.extend(inputs.files.iter().cloned()),
                Word::Flagged { name, flag } => {
                    out.extend(self.items(name).iter().flat_map(|i| [flag.clone(), i.clone()]));
                }
                Word::Text(t) => match t.lone() {
                    // a word that is only a value's name gives each of its items (06.150)
                    Some(OpHole::Named(name)) if self.spec.is_value(name) => {
                        out.extend(self.items(name).iter().cloned())
                    }
                    Some(hole) => out.extend(self.value(hole, positional, inputs).map(Cow::into_owned)),
                    None => out.push(t.fill(|h| self.value(h, positional, inputs).unwrap_or_default())),
                },
            }
        }
        if self.decl.rest && !took_rest {
            out.extend(rest.iter().cloned());
        }
        if let (Some(layer), Some(arg)) = (
            inputs.config.as_ref().or(self.resolved.personal_layer.as_ref()),
            self.spec.config.as_ref().and_then(|c| c.personal.arg.as_ref()),
        ) {
            out.push(arg.clone());
            out.push(layer.to_string_lossy().into_owned());
        }
        out
    }

    /// The items of the tool's value `name` in the unit (06.150).
    fn items(&self, name: &str) -> &[String] {
        self.resolved.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// What `hole` names in a run with `inputs`; `None`: this run has none.
    fn value<'v>(&'v self, hole: &'v OpHole, positional: &'v [String], inputs: &'v OpInputs) -> Option<Cow<'v, str>> {
        let path = |p: &'v PathBuf| p.to_string_lossy();
        let run = inputs.run.as_ref();
        match hole {
            OpHole::Param(n) => positional.get(usize::try_from(*n).ok()?.checked_sub(1)?).map(|a| a.as_str().into()),
            OpHole::File => inputs.files.first().map(|f| f.as_str().into()),
            OpHole::Base => inputs.base.as_deref().map(Cow::from),
            OpHole::Report => run.map(|r| path(&r.report)),
            OpHole::Scratch => run.map(|r| path(&r.scratch)),
            OpHole::Cache => run.map(|r| r.scratch.join("cache").to_string_lossy().into_owned().into()),
            OpHole::Dir => inputs.cwd.as_ref().map(path),
            OpHole::StateDir => inputs.state_dir.as_ref().map(path),
            OpHole::Named(n) if self.spec.is_value(n) => self.items(n).first().map(|i| i.as_str().into()),
            OpHole::Named(n) => run.and_then(|r| r.written.get(n)).map(path),
        }
    }

    /// The invocation of this call through `runner` (06.43, 06.44).
    pub fn invocation(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Invocation {
        let argv: Vec<String> = self.resolved.argv.iter().cloned().chain(self.words(inputs)).collect();
        let mut inv = runner.invocation(&self.spec, &argv);
        if let Some(d) = &inputs.cwd {
            inv = inv.cwd(d);
        }
        if let (true, Some(bytes)) = (self.decl.stdin, &inputs.stdin) {
            inv = inv.stdin(bytes.clone());
        }
        inv.timeout(inputs.timeout)
    }

    /// Runs the call: the one way any caller runs a tool operation (06.43, 06.155). A running server that answers
    /// the operation is asked; otherwise its command line runs, and a usage error is read out of its output
    /// (06.47, 06.48).
    pub fn run(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> OpOutcome {
        if inputs.config.is_none()
            && let Some(out) = crate::served::ask(self, runner, inputs)
        {
            return OpOutcome::Ran(out);
        }
        if inputs.overlay.is_some() {
            return OpOutcome::Unserved("its server did not answer".to_owned());
        }
        match inputs.copies.as_ref().map(|c| c.made(inputs)) {
            None => self.command(runner, inputs),
            Some(Ok(on_copies)) => self.command(runner, &on_copies),
            Some(Err(error)) => {
                OpOutcome::Failed(RunFailure::CouldNotStart { tool: self.resolved.tool.clone(), error })
            }
        }
    }

    /// The call's command line, run.
    pub(crate) fn command(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> OpOutcome {
        let inv = self.invocation(runner, inputs);
        match runner.run(&self.resolved.tool, &inv) {
            Ok(out) => match self.usage_error(&out, inputs) {
                Some(u) => OpOutcome::Usage(u),
                None => OpOutcome::Ran(out),
            },
            Err(f) => OpOutcome::Failed(f),
        }
    }

    /// The usage error `out` shows, if any: an exit status in `usage.exit` with a line matching `usage.pattern`.
    /// An operation that reads stdin never gives one (06.48).
    pub fn usage_error(&self, out: &ToolOutput, inputs: &OpInputs) -> Option<UsageError> {
        if self.decl.stdin {
            return None;
        }
        let Usage::Signature { exit, pattern } = &self.spec.usage else {
            return None;
        };
        let code = out.code()?;
        if !exit.contains(&code) {
            return None;
        }
        let both = out.both();
        let line = both.lines().find(|l| pattern.is_match(l))?;
        Some(UsageError {
            tool: self.resolved.tool.clone(),
            version: self.version.clone(),
            words: format!("{} {}", self.resolved.tool, self.words(inputs).join(" ")),
            line: line.to_owned(),
        })
    }
}

/// Binds `call` in `unit`: the resolution (made once, in `table`), the range covering its version and the
/// range's template (06.34–06.36, 06.41).
pub fn bind(table: &ToolTable<'_>, unit: &dyn UnitView, call: &OpCall) -> Result<BoundOp, Refusal> {
    let resolved = table.resolve(unit, &call.tool).map_err(Refusal::Unavailable)?;
    bind_resolved(table.specs(), resolved, call)
}

/// Binds `call` to a tool already resolved: the range covering its version and the range's template (06.34–06.36,
/// 06.41).
pub fn bind_resolved(specs: &ToolSpecs, resolved: ResolvedTool, call: &OpCall) -> Result<BoundOp, Refusal> {
    let spec = specs
        .get(&resolved.tool)
        .cloned()
        .ok_or_else(|| Refusal::Unavailable(Unavailable::NoTool { tool: resolved.tool.clone() }))?;
    bind_spec(spec, resolved, call)
}

impl BoundOp {
    /// Another operation of the same resolved tool, bound.
    pub(crate) fn sibling(&self, op: &OpName) -> Result<BoundOp, Refusal> {
        let call = OpCall { tool: self.resolved.tool.clone(), op: op.clone(), args: Vec::new() };
        bind_spec(self.spec.clone(), self.resolved.clone(), &call)
    }
}

fn bind_spec(spec: Arc<Tool>, resolved: ResolvedTool, call: &OpCall) -> Result<BoundOp, Refusal> {
    let decl = spec
        .operations
        .get(&call.op)
        .cloned()
        .ok_or_else(|| Refusal::NoOperation { tool: resolved.tool.clone(), op: call.op.clone() })?;
    let version = resolved
        .version
        .clone()
        .ok_or_else(|| Refusal::NoOperation { tool: resolved.tool.clone(), op: call.op.clone() })?;
    let Some(span) = spec.span(&version) else {
        // No range covers the version (06.36).
        let oldest = spec.oldest().cloned();
        return Err(Refusal::Unavailable(Unavailable::NotCovered { tool: resolved.tool.clone(), version, oldest }));
    };
    let Some(template) = span.ops.get(&call.op).cloned().flatten() else {
        let need = spec
            .versions
            .iter()
            .flat_map(|v| &v.spans)
            .find(|s| s.from > version && s.ops.get(&call.op).is_some_and(Option::is_some))
            .map(|s| s.from.clone());
        return Err(Refusal::Cannot { tool: resolved.tool.clone(), version, op: call.op.clone(), need });
    };
    let (args, codes) = match spec.readers.get(&call.op).map(|r| r.args) {
        Some(ArgsFrom::Codes) => (Vec::new(), Codes::Only(call.args.clone())),
        Some(ArgsFrom::Nothing | ArgsFrom::Files) | None => (call.args.clone(), Codes::Every),
    };
    Ok(BoundOp { spec, resolved, version, op: call.op.clone(), decl, template, args, codes })
}

/// The name `version` uses for `code`: the code itself from its rename's `since`, the last earlier name before;
/// refused with `code-too-new` before `codes.<code>.since` (06.52, 06.54, 06.55).
pub fn code_on_release(spec: &Tool, code: &str, version: &Version) -> Result<String, Refusal> {
    if let Some(since) = spec.codes.since.get(code)
        && version < since
    {
        return Err(Refusal::CodeTooNew {
            tool: spec.id.clone(),
            code: code.to_owned(),
            since: since.clone(),
            version: version.clone(),
        });
    }
    let renamed = spec.codes.renames.iter().find(|r| r.code == code && *version < r.since);
    Ok(match renamed.and_then(|r| r.earlier.last()) {
        Some(earlier) => earlier.clone(),
        None => code.to_owned(),
    })
}

/// The code a diagnostic counts as (06.54): a name an older release reported, mapped to the current `code`.
pub fn canonical_code(spec: &Tool, reported: &str, version: &Version) -> String {
    spec.codes
        .renames
        .iter()
        .find(|r| *version < r.since && r.earlier.iter().any(|e| e == reported))
        .map_or_else(|| reported.to_owned(), |r| r.code.clone())
}

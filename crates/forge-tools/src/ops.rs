//! Operations (06.33–06.42, 06.47–06.55): an operation call `{tool, op, args}` bound to a resolved tool's words
//! on its release, their placeholders filled into words, refusals typed and rendered once, usage errors read the same
//! way for every caller, and tool codes mapped across renames.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_core::world::proc::Invocation;
use forge_packs::ids::OpName;

use crate::output::ToolOutput;
use crate::resolve::{ResolvedTool, ToolTable, Unavailable, run_as};
use crate::runner::{RunFailure, ToolRunner};
use forge_packs::model::support::{Operation, Tool, Usage};
use forge_packs::model::tool_ops::{OpHole, SelectHole, Word};

use crate::unit::UnitView;
use forge_packs::Catalog;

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
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// The tool is unavailable in the unit.
    #[error(transparent)]
    Unavailable(Unavailable),
    /// The installed release cannot do the operation (06.35).
    #[error("not enforced: {}", cannot(.tool, .version, .op, .need.as_deref()))]
    Cannot {
        /// The tool that runs.
        tool: ToolId,
        /// Its version.
        version: Version,
        /// The operation.
        op: OpName,
        /// The releases that can, if any: from the first one, up to one that cannot any more.
        need: Option<Box<(Version, Option<Version>)>>,
    },
    /// An expected code the installed release does not have (06.52).
    #[error("{code} needs {tool} ≥ {since}; this project has {version}")]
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
    #[error("invalid rule: {tool} has no operation {op}")]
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
            Refusal::Cannot { tool, version, op, need } => Some(cannot(tool, version, op, need.as_deref())),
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

/// What a release that cannot do `op` leaves, with those that can (06.35).
fn cannot(tool: &ToolId, version: &Version, op: &OpName, need: Option<&(Version, Option<Version>)>) -> String {
    let before = |end: &Version| format!(", before {end}");
    let need = need.map(|(from, end)| {
        format!(" (it needs {tool} {from} or later{})", end.as_ref().map(before).unwrap_or_default())
    });
    format!("{tool} {version} cannot {op}{}", need.unwrap_or_default())
}

/// How long a run of a tool outside a rule run may take when its caller gives no time (06.165): pack code's call
/// outside a rule run, an audit, a setup's operation, a formatter.
pub const OUTSIDE_RUN_TIMEOUT: Duration = Duration::from_secs(300);

/// What one invocation of an operation gets, beyond the call's arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpInputs {
    /// `{file}` (one) or `{files}` (many), repository-relative or absolute.
    pub files: Vec<String>,
    /// `{base}`: the change's base copy.
    pub base: Option<String>,
    /// `{scratch}`, the run's own directory, holding the files it `prepares`; `{cache}` is in it.
    pub scratch: Option<PathBuf>,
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
    /// Forge's copies of the files given, which the run reads instead (`copies`).
    pub copies: Option<Copies>,
    /// The configuration file this run is given in place of the unit's layer (08.26), by the tool's
    /// `config.flag`: no running server has it, so the command line runs.
    pub config: Option<PathBuf>,
}

impl Default for OpInputs {
    fn default() -> OpInputs {
        OpInputs {
            files: Vec::new(),
            base: None,
            scratch: None,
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

/// The files of a run read with some texts hidden (`copies`): a server answering the operation is shown them so
/// (06.155); its command line runs from `dir`, which holds a copy of each at its path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copies {
    /// The texts hidden, each by as many `x`.
    pub hide: Vec<String>,
    /// Where the copies are written, for the command line.
    pub dir: PathBuf,
}

/// Where the copy of the given file `f` is, in the directory of the copies: an absolute one by its name.
fn place(f: &str) -> PathBuf {
    let p = std::path::Path::new(f);
    if p.is_absolute() { PathBuf::from(p.file_name().unwrap_or_default()) } else { p.to_path_buf() }
}

impl Copies {
    /// Each text hidden, with what stands for it.
    fn hidden(&self) -> Vec<(&str, String)> {
        self.hide.iter().map(|text| (text.as_str(), "x".repeat(text.len()))).collect()
    }

    /// The text of `file` as its copy shows it; `None` when it cannot be read.
    pub(crate) fn text(&self, file: &std::path::Path) -> Option<String> {
        let text = std::fs::read_to_string(file).ok()?;
        Some(self.hidden().iter().fold(text, |t, (from, to)| t.replace(from, to)))
    }

    /// `inputs` run on copies: each given file written under `dir` (at its path, an absolute one by its name) with
    /// its texts hidden, and the run made from `dir` (even when no file is given: the tool starts there).
    fn made(&self, inputs: &OpInputs) -> Result<OpInputs, String> {
        // an earlier run's copies are not this run's
        let _ = std::fs::remove_dir_all(&self.dir);
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let from = inputs.cwd.clone().unwrap_or_default();
        let hidden = self.hidden();
        let mut files = Vec::new();
        for f in &inputs.files {
            let at = place(f);
            let texts = hidden.iter().map(|(a, b)| (*a, b.as_str()));
            forge_core::fs::copy_replacing(&from.join(f), &self.dir.join(&at), texts)
                .map_err(|(p, e)| format!("{}: {e}", p.display()))?;
            files.push(at.to_string_lossy().into_owned());
        }
        Ok(OpInputs { files, cwd: Some(self.dir.clone()), copies: None, ..inputs.clone() })
    }

    /// Those of `files`, given from the directory `from`, whose copies the run changed or deleted (06.175).
    pub fn changed<'f>(&self, from: &std::path::Path, files: &'f [String]) -> Vec<&'f str> {
        let hidden = self.hidden();
        let changed = |f: &&String| {
            let texts = hidden.iter().map(|(a, b)| (*a, b.as_str()));
            let given = forge_core::fs::read_replacing(&from.join(f), texts);
            given.is_ok_and(|given| std::fs::read(self.dir.join(place(f))).ok() != Some(given))
        };
        files.iter().filter(changed).map(String::as_str).collect()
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
    /// The line `usage.matches` matched on.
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
    /// The tool ran: its output, to read or to pass through (06.51).
    Ran(ToolOutput),
    /// The tool rejected its command line.
    Usage(UsageError),
    /// The tool gave no output to read.
    Failed(RunFailure),
    /// No server answered it, and no command line can: it was given other texts for files, which only a server reads
    /// (06.156), or it has none (06.155). Not a `Failed`: the tool was not run.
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

/// The note of a run only a server could answer, and none did (06.155, 06.156).
pub fn unserved_note(why: &str) -> Note {
    Note::new(NoteKind::ForgeFailure, why)
}

/// An operation call bound to the resolved tool and its template on that release: ready to run.
#[derive(Debug, Clone)]
pub struct BoundOp {
    spec: Arc<Tool>,
    resolved: ResolvedTool,
    op: OpName,
    decl: Operation,
    /// The program it runs, with the words before its own.
    argv: Vec<String>,
    template: Vec<Word>,
    args: Vec<String>,
    /// The words that switch on the codes it is told (`select`), after its own.
    selected: Vec<String>,
}

impl BoundOp {
    /// The command line of a run with `inputs`.
    pub fn command_line(&self, inputs: &OpInputs) -> Vec<String> {
        self.argv.iter().cloned().chain(self.words(inputs)).collect()
    }

    /// The tool's spec (after substitution).
    pub fn spec(&self) -> &Tool {
        &self.spec
    }

    /// The resolved tool.
    pub fn resolved(&self) -> &ResolvedTool {
        &self.resolved
    }

    /// The version the operation is bound for; `None` for a tool whose file names no releases (`python`): it is never
    /// asked for one, and its operations are the same on each.
    pub fn version(&self) -> Option<&Version> {
        self.resolved.version.as_ref()
    }

    /// The operation.
    pub fn op(&self) -> &OpName {
        &self.op
    }

    /// The call's arguments.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// The words that switch on the codes it was told; none when it was told none.
    pub fn selected(&self) -> &[String] {
        &self.selected
    }

    /// This call told `codes`, each by its name on this release, one it does not have left out: its command runs, no
    /// server knows them (06.173).
    pub fn selecting<'k>(mut self, codes: impl IntoIterator<Item = &'k String>) -> BoundOp {
        let names = codes.into_iter().filter_map(|code| code_on_release(&self.spec, code, self.version()).ok());
        let names = names.collect::<Vec<_>>().join(",");
        self.selected =
            self.decl.select.iter().map(|word| word.fill(|SelectHole::Codes| names.as_str().into())).collect();
        self.decl.served = None;
        self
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

    /// Whether its words name a value of the unit that has no item, but where it brings its own flag (06.150).
    pub(crate) fn lacks_a_value(&self) -> bool {
        let lacks = |h: &OpHole| matches!(h, OpHole::Named(n) if self.spec.is_value(n) && self.items(n).is_empty());
        self.template.iter().any(|w| matches!(w, Word::Text(t) if t.holes().any(lacks)))
    }

    /// The tool's words for this call: the template filled with the call's arguments and `inputs` (06.39), the
    /// personal layer argument appended when a layer applies (06.45).
    pub fn words(&self, inputs: &OpInputs) -> Vec<String> {
        let (positional, rest) = self.args.split_at(self.decl.params().min(self.args.len()));
        let mut out = Vec::new();
        for w in &self.template {
            match w {
                Word::Args => out.extend(rest.iter().cloned()),
                Word::Files => out.extend(inputs.files.iter().cloned()),
                Word::Unset { keys, word } => {
                    let set = self.resolved.settings.as_ref().is_some_and(|said| !keys.matches(said).is_empty());
                    out.extend((!set).then(|| word.clone()));
                }
                Word::Theirs { names, ours } => {
                    let theirs = names.iter().find_map(|name| self.resolved.theirs.get(name)).cloned();
                    let file = theirs.or_else(|| Some(inputs.scratch.as_ref()?.join(ours)));
                    out.extend(file.map(|file| file.to_string_lossy().into_owned()));
                }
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
        out.extend(self.selected.iter().cloned());
        if let (Some(layer), Some(flag)) = (
            inputs.config.as_ref().or(self.resolved.personal_layer.as_ref()),
            self.spec.config.as_ref().and_then(|c| c.flag.as_ref()),
        ) {
            out.push(flag.clone());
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
        let scratch = inputs.scratch.as_ref();
        match hole {
            OpHole::Param(n) => positional.get(usize::try_from(*n).ok()?.checked_sub(1)?).map(|a| a.as_str().into()),
            OpHole::File => inputs.files.first().map(|f| f.as_str().into()),
            OpHole::Base => inputs.base.as_deref().map(Cow::from),
            OpHole::Scratch => scratch.map(path),
            OpHole::Cache => scratch.map(|s| s.join("cache").to_string_lossy().into_owned().into()),
            OpHole::Dir => inputs.cwd.as_ref().map(path),
            OpHole::StateDir => inputs.state_dir.as_ref().map(path),
            OpHole::Named(n) => self.items(n).first().map(|i| i.as_str().into()),
        }
    }

    /// The invocation of this call through `runner` (06.43, 06.44).
    pub fn invocation(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Invocation {
        let mut inv = runner.invocation(&self.spec, &self.command_line(inputs));
        if let Some(d) = &inputs.cwd {
            inv = inv.cwd(d);
        }
        if let (true, Some(bytes)) = (self.decl.reads_stdin(), &inputs.stdin) {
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
            return OpOutcome::Unserved("not checked at the base: its server did not answer".to_owned());
        }
        if self.decl.args.is_empty() {
            return OpOutcome::Unserved(format!("not checked: the server of {} did not answer", self.spec.label));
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

    /// The usage error `out` shows, if any: an exit status in `usage.exit` with `usage.matches` in its whole
    /// output.
    /// An operation that reads stdin never gives one (06.48).
    pub fn usage_error(&self, out: &ToolOutput, inputs: &OpInputs) -> Option<UsageError> {
        if self.decl.reads_stdin() {
            return None;
        }
        let Usage { exit, matches } = self.spec.usage.as_ref()?;
        let code = out.code()?;
        if !exit.contains(&code) {
            return None;
        }
        let both = out.both();
        // the line the match ends on: a `\s` or a `[^ ]` at its start may have taken the end of the one before
        let end = matches.find(&both)?.end();
        let start = both[..end].rfind('\n').map_or(0, |at| at + 1);
        let line = both[start..].lines().next().unwrap_or_default();
        Some(UsageError {
            tool: self.resolved.tool.clone(),
            version: self.version()?.clone(),
            words: format!("{} {}", self.resolved.tool, self.words(inputs).join(" ")),
            line: line.to_owned(),
        })
    }
}

/// Binds `call` in `unit`: the resolution (made once, in `table`), its template on the
/// resolved version (06.34–06.36, 06.41).
pub fn bind(table: &ToolTable<'_>, unit: &dyn UnitView, call: &OpCall) -> Result<BoundOp, Refusal> {
    let resolved = table.resolve(unit, &call.tool).map_err(Refusal::Unavailable)?;
    bind_resolved(table.catalog(), resolved, call)
}

/// Binds `call` to a tool already resolved: its template on that version (06.34–06.36,
/// 06.41).
pub fn bind_resolved(catalog: &Catalog, resolved: ResolvedTool, call: &OpCall) -> Result<BoundOp, Refusal> {
    let spec = catalog
        .tool(&resolved.tool)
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
    let argv = match &decl.program {
        None => resolved.argv.clone(),
        Some(program) => run_as(&resolved.argv, program).ok_or_else(|| {
            let looked = vec![resolved.provenance];
            Refusal::Unavailable(Unavailable::NotInstalled { label: program.clone(), looked })
        })?,
    };
    let Some(version) = resolved.version.clone() else {
        let template = decl.args.always().cloned().unwrap_or_default();
        let (op, args) = (call.op.clone(), call.args.clone());
        return Ok(BoundOp { spec, resolved, op, decl, argv, template, args, selected: Vec::new() });
    };
    if !spec.covers(&version) {
        // 06.36
        let covers = spec.oldest().cloned();
        return Err(Refusal::Unavailable(Unavailable::NotCovered { tool: resolved.tool.clone(), version, covers }));
    }
    // one only its server answers has no words
    let written = decl.args.at(&version).cloned().or_else(|| decl.args.is_empty().then(Vec::new));
    let Some(template) = written else {
        let spans = decl.args.spans(spec.oldest().unwrap_or(&version));
        let need = spans.iter().find(|(from, _)| **from > version).or(spans.last());
        let need = need.map(|(from, end)| Box::new(((*from).clone(), end.cloned())));
        return Err(Refusal::Cannot { tool: resolved.tool.clone(), version, op: call.op.clone(), need });
    };
    let (op, args) = (call.op.clone(), call.args.clone());
    Ok(BoundOp { spec, resolved, op, decl, argv, template, args, selected: Vec::new() })
}

/// The name `version` uses for `code` ([`forge_packs::model::tool_release::Codes::name_on`]); refused with
/// `code-too-new` before the release that added it (06.52, 06.54, 06.55).
pub fn code_on_release(spec: &Tool, code: &str, version: Option<&Version>) -> Result<String, Refusal> {
    let Some(version) = version else { return Ok(code.to_owned()) };
    match spec.codes.since(code).filter(|since| version < since) {
        Some(since) => Err(Refusal::CodeTooNew {
            tool: spec.id.clone(),
            code: code.to_owned(),
            since: since.clone(),
            version: version.clone(),
        }),
        None => Ok(spec.codes.name_on(code, version).to_owned()),
    }
}

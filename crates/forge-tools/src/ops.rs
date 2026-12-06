//! Operations (06.33–06.42, 06.47–06.55): an operation call `{tool, op, args}` bound to a resolved tool's range
//! template, its placeholders filled into words, refusals typed and rendered once, usage errors read the same
//! way for every caller, and tool codes mapped across renames.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_core::version::Version;
use forge_core::world::proc::Invocation;
use forge_packs::ids::OpName;
use forge_packs::model::support::{
    OpFiles, Rest, TemplatePart, Usage, template_parts, template_placeholders,
};

use crate::output::ToolOutput;
use crate::read::ArgsFrom;
use crate::resolve::{ResolvedTool, ToolResolver, ToolTable, Unavailable};
use crate::runner::{RunFailure, ToolRunner};
use crate::spec::{InputMode, OpSpec, ToolSpec, ToolSpecs};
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
    /// No range covers the version (06.36).
    NotCovered {
        /// The tool that runs.
        tool: ToolId,
        /// Its version.
        version: Version,
        /// The oldest release covered.
        oldest: Option<Version>,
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
            Refusal::Cannot { .. } | Refusal::NotCovered { .. } | Refusal::CodeTooNew { .. } => {
                NoteKind::NotEnforced
            }
            Refusal::NoOperation { .. } => NoteKind::ForgeFailure,
        }
    }

    /// The one note it gives.
    pub fn note(&self) -> Note {
        Note::new(self.note_kind(), self.to_string())
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unavailable(u) => u.fmt(f),
            Refusal::Cannot {
                tool,
                version,
                op,
                need,
            } => {
                write!(f, "not enforced: {tool} {version} cannot {op}")?;
                if let Some(n) = need {
                    write!(f, " (it needs {tool} {n} or later)")?;
                }
                Ok(())
            }
            Refusal::NotCovered {
                tool,
                version,
                oldest,
            } => {
                write!(
                    f,
                    "not enforced: no Forge tool file covers {tool} {version}"
                )?;
                if let Some(o) = oldest {
                    write!(f, " (Forge drives {tool} {o} and later)")?;
                }
                Ok(())
            }
            Refusal::CodeTooNew {
                tool,
                code,
                since,
                version,
            } => {
                write!(
                    f,
                    "{code} needs {tool} ≥ {since}; this project has {version}"
                )
            }
            Refusal::NoOperation { tool, op } => {
                write!(f, "invalid rule: {tool} has no operation {op}")
            }
        }
    }
}

/// What one invocation of an operation gets, beyond the call's arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpInputs {
    /// `{file}` (one) or `{files}` (many), repository-relative or absolute, as the reader decided.
    pub files: Vec<String>,
    /// `{base}`: the change's base copy.
    pub base: Option<String>,
    /// The reader's own placeholders (`{config}` and its other `writes`, `{report}`, `{scratch}`, `{cache}`,
    /// `{dir}`), declared by the reader.
    pub reader: BTreeMap<String, String>,
    /// Standard input, for an operation that reads it.
    pub stdin: Option<Vec<u8>>,
    /// The working directory; Forge's own when `None`.
    pub cwd: Option<PathBuf>,
    /// The timeout, from the run's policy.
    pub timeout: Option<Duration>,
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
        Note::new(NoteKind::NotEnforced, self.to_string())
            .about(NoteSubject::Tool(self.tool.clone()))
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
}

/// An operation call bound to the resolved tool and the template of its range: ready to run.
#[derive(Debug, Clone)]
pub struct BoundOp {
    spec: Arc<ToolSpec>,
    resolved: ResolvedTool,
    op: OpName,
    decl: OpSpec,
    template: Vec<String>,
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
    /// The codes the call names (`args: codes`).
    pub fn codes(&self) -> &Codes {
        &self.codes
    }

    /// Whether a finding of `code` is kept: every one, or one of the call's codes when it names codes.
    pub fn keeps(&self, code: Option<&str>) -> bool {
        match &self.codes {
            Codes::Every => true,
            Codes::Only(codes) => code.is_some_and(|c| codes.iter().any(|k| k == c)),
        }
    }

    /// The tool's spec (after substitution).
    pub fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    /// The resolved tool.
    pub fn resolved(&self) -> &ResolvedTool {
        &self.resolved
    }

    /// The operation.
    pub fn op(&self) -> &OpName {
        &self.op
    }

    /// Its declaration.
    pub fn decl(&self) -> &OpSpec {
        &self.decl
    }

    /// The tool's words for this call: the template filled with the call's arguments and `inputs` (06.39), the
    /// personal layer argument appended when a layer applies (06.45).
    pub fn words(&self, inputs: &OpInputs) -> Vec<String> {
        let params = usize::try_from(self.decl.params).unwrap_or(usize::MAX);
        let (positional, rest) = self.args.split_at(params.min(self.args.len()));
        let mut out = Vec::new();
        let mut took_rest = false;
        for w in &self.template {
            match w.as_str() {
                "{args}" => {
                    out.extend(rest.iter().cloned());
                    took_rest = true;
                }
                "{files}" => out.extend(inputs.files.iter().cloned()),
                _ => {
                    if template_placeholders(w).contains(&"args") {
                        took_rest = true;
                    }
                    out.push(self.fill(w, positional, rest, inputs));
                }
            }
        }
        if self.decl.rest == Rest::Allowed && !took_rest {
            out.extend(rest.iter().cloned());
        }
        if let (Some(layer), Some(arg)) = (
            &self.resolved.personal_layer,
            self.spec
                .config
                .as_ref()
                .and_then(|c| c.personal.arg.as_ref()),
        ) {
            out.push(arg.clone());
            out.push(layer.to_string_lossy().into_owned());
        }
        out
    }

    fn fill(
        &self,
        word: &str,
        positional: &[String],
        rest: &[String],
        inputs: &OpInputs,
    ) -> String {
        let mut out = String::with_capacity(word.len());
        for part in template_parts(word) {
            let name = match part {
                TemplatePart::Text(t) => {
                    out.push_str(t);
                    continue;
                }
                TemplatePart::Placeholder(n) => n,
            };
            let value = match name {
                "args" => Some(rest.join(" ")),
                "file" => inputs.files.first().cloned(),
                "files" => Some(inputs.files.join(" ")),
                "base" => inputs.base.clone(),
                n => match n.parse::<usize>() {
                    Ok(k) if k >= 1 => positional.get(k - 1).cloned(),
                    _ => inputs.reader.get(n).cloned(),
                },
            };
            match value {
                Some(v) => out.push_str(&v),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
        }
        out
    }

    /// The invocation of this call through `runner` (06.43, 06.44).
    pub fn invocation(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Invocation {
        let argv: Vec<String> = self
            .resolved
            .argv
            .iter()
            .cloned()
            .chain(self.words(inputs))
            .collect();
        let mut inv = runner.invocation(&self.spec, &argv);
        if let Some(d) = &inputs.cwd {
            inv = inv.cwd(d);
        }
        if let (InputMode::Stdin, Some(bytes)) = (self.decl.input, &inputs.stdin) {
            inv = inv.stdin(bytes.clone());
        }
        if let Some(t) = inputs.timeout {
            inv = inv.timeout(t);
        }
        inv
    }

    /// Runs the call and reads a usage error out of its output (06.47, 06.48).
    pub fn run(&self, runner: &ToolRunner<'_>, inputs: &OpInputs) -> OpOutcome {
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
        if self.decl.input == InputMode::Stdin {
            return None;
        }
        let Usage::Signature { exit, pattern } = &self.spec.tool.usage else {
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
            version: self.resolved.version.clone(),
            words: format!("{} {}", self.resolved.tool, self.words(inputs).join(" ")),
            line: line.to_owned(),
        })
    }

    /// The name the installed release uses for `code` (06.54), or the refusal when it is too new (06.52).
    pub fn code_name(&self, code: &str) -> Result<String, Refusal> {
        code_on_release(&self.spec, code, &self.resolved.version)
    }
}

/// Binds `call` in `unit`: the resolution (made once, in `table`), the range covering its version and the
/// range's template (06.34–06.36, 06.41).
pub fn bind(
    table: &mut ToolTable,
    resolver: &ToolResolver<'_>,
    unit: &dyn UnitView,
    call: &OpCall,
) -> Result<BoundOp, Refusal> {
    let resolved = table
        .resolve(resolver, unit, &call.tool)
        .clone()
        .map_err(Refusal::Unavailable)?;
    bind_resolved(resolver.specs(), resolved, call)
}

/// Binds `call` to a tool already resolved: the range covering its version and the range's template (06.34–06.36,
/// 06.41).
pub fn bind_resolved(
    specs: &ToolSpecs,
    resolved: ResolvedTool,
    call: &OpCall,
) -> Result<BoundOp, Refusal> {
    let spec = specs.get(&resolved.tool).cloned().ok_or_else(|| {
        Refusal::Unavailable(Unavailable::NoTool {
            tool: resolved.tool.clone(),
        })
    })?;
    let decl = spec
        .ops
        .get(&call.op)
        .cloned()
        .ok_or_else(|| Refusal::NoOperation {
            tool: resolved.tool.clone(),
            op: call.op.clone(),
        })?;
    let Some(span) = spec.span(&resolved.version) else {
        return Err(Refusal::NotCovered {
            tool: resolved.tool.clone(),
            version: resolved.version.clone(),
            oldest: spec.oldest().cloned(),
        });
    };
    let Some(template) = span.ops.get(&call.op).cloned().flatten() else {
        let need = spec
            .tool
            .versions
            .iter()
            .flat_map(|v| &v.spans)
            .find(|s| s.from > resolved.version && s.ops.get(&call.op).is_some_and(Option::is_some))
            .map(|s| s.from.clone());
        return Err(Refusal::Cannot {
            tool: resolved.tool.clone(),
            version: resolved.version.clone(),
            op: call.op.clone(),
            need,
        });
    };
    let (args, codes) = match spec.readers.get(&call.op).map(|r| r.args) {
        Some(ArgsFrom::Codes) => (Vec::new(), Codes::Only(call.args.clone())),
        Some(ArgsFrom::Nothing | ArgsFrom::Files) | None => (call.args.clone(), Codes::Every),
    };
    Ok(BoundOp {
        spec,
        resolved,
        op: call.op.clone(),
        decl,
        template,
        args,
        codes,
    })
}

/// The name `version` uses for `code`: the code itself from its rename's `since`, the last earlier name before;
/// refused with `code-too-new` before `codes.<code>.since` (06.52, 06.54, 06.55).
pub fn code_on_release(spec: &ToolSpec, code: &str, version: &Version) -> Result<String, Refusal> {
    if let Some(since) = spec.tool.codes.since.get(code)
        && version < since
    {
        return Err(Refusal::CodeTooNew {
            tool: spec.id().clone(),
            code: code.to_owned(),
            since: since.clone(),
            version: version.clone(),
        });
    }
    let renamed = spec
        .tool
        .codes
        .renames
        .iter()
        .find(|r| r.code == code && *version < r.since);
    Ok(match renamed.and_then(|r| r.earlier.last()) {
        Some(earlier) => earlier.clone(),
        None => code.to_owned(),
    })
}

/// The code a diagnostic counts as (06.54): a name an older release reported, mapped to the current `code`.
pub fn canonical_code(spec: &ToolSpec, reported: &str, version: &Version) -> String {
    spec.tool
        .codes
        .renames
        .iter()
        .find(|r| *version < r.since && r.earlier.iter().any(|e| e == reported))
        .map_or_else(|| reported.to_owned(), |r| r.code.clone())
}

/// Whether an operation takes files, as a reader decides what to hand it.
pub fn takes_files(decl: &OpSpec) -> bool {
    decl.files != OpFiles::None
}

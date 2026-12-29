//! The served port (06.155): the repository's running servers as every tool run, and every code question of a run,
//! reaches them. forge-services implements it over the running type service and forge-project hands it to the
//! Project's tool table; nothing reaches a server another way. Then an operation a server answers: its diagnostics
//! as findings field by field, which the operation's `findings` read as those of its command line.

use forge_core::relpath::under;
use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::output::Severity;
use forge_packs::ids::OpName;
use forge_packs::model::reading::Fields;
use forge_packs::model::support::ServedAsk;
use forge_packs::model::tool_findings::Findings;
use forge_sdk::lsp::diagnostic;
use forge_sdk::types::{Asked, DiagSeverity, Diagnostic, Match, Overlaid, ServedFile, Verdict};

use crate::ops::{BoundOp, OpInputs};
use crate::output::ToolOutput;
use crate::runner::ToolRunner;

/// Why the running servers gave no answer to a code question, for the person (`the type service is not running: …`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NoAnswer(pub String);

/// The repository's running servers, as every tool run and every code question reaches them (06.155, 04.27):
/// asked only, never started (06.126: whoever needs them started them first).
pub trait Servers: Send + Sync + std::fmt::Debug {
    /// The repository, absolute: asked files are named relative to it.
    fn root(&self) -> &Path;

    /// `asked` of the running server of `tool` in the unit's service, within `within`; `None` when it does not answer.
    fn served(&self, unit: &str, tool: &ToolId, asked: Asked, within: std::time::Duration) -> Option<Vec<ServedFile>>;

    /// The verdict of each of `matches` (a rule's `where`, 04.27) from the server of `tool` in the unit's running
    /// service, waited for while its answers progress within `within` (06.162).
    fn verdicts(
        &self,
        unit: &str,
        tool: &ToolId,
        matches: &[Match],
        within: std::time::Duration,
    ) -> Result<Vec<Verdict>, NoAnswer>;
}

/// What the running server answering `bound`'s operation gives in place of its command line (06.155), asked in
/// the unit `inputs` names. What it is asked of is what the command line would read: the files given and the paths
/// among its arguments (from the run's directory; a folder: its files), else the whole project. A whole-project
/// ask is narrowed to them; a file-by-file ask is given them, a folder's files being those its `listed_by` operation
/// names. Forge's copies are shown to it as their texts. `None`: no server answers it here.
pub(crate) fn ask(bound: &BoundOp, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Option<ToolOutput> {
    let served = bound.decl().served.as_ref()?;
    let servers = runner.servers()?;
    let (unit, cwd) = (inputs.unit.as_deref()?, inputs.cwd.as_deref()?);
    let spec = bound.spec();
    let serves = spec.language_server.as_ref()?;
    let root = servers.root();
    // an option is refused at load (06.155): only paths reach here
    let selected: Vec<&str> = inputs.files.iter().chain(bound.args()).map(String::as_str).collect();
    let in_repo = |f: &str| forge_core::relpath::relative_to(root, &cwd.join(f));
    let selected: Vec<String> = selected.into_iter().map(in_repo).collect::<Option<_>>()?;
    let (folders, files): (Vec<String>, Vec<String>) = selected.into_iter().partition(|f| root.join(f).is_dir());
    let whole = folders.is_empty() && files.is_empty();
    let asked_files = if served.method.per_file() {
        let mut asked = files.clone();
        if whole || !folders.is_empty() {
            let named = listed(bound, runner, served.listed_by.as_ref()?, inputs)?;
            let named = named.iter().map(|f| in_repo(f)).collect::<Option<Vec<_>>>()?;
            asked.extend(named.into_iter().filter(|f| whole || folders.iter().any(|d| under(d, f))));
        }
        asked
    } else {
        Vec::new()
    };
    // the files of its language only: the others are not the server's to read
    let read = |p: &str| serves.reads.language_id(p).is_some();
    let copies = inputs
        .copies
        .iter()
        .flat_map(|c| files.iter().filter_map(|f| Some(Overlaid { path: f.clone(), text: c.text(&root.join(f))? })));
    // what an operation reads on stdin is its file's text
    let stdin = match (&inputs.stdin, files.as_slice()) {
        (Some(bytes), [file]) if bound.decl().reads_stdin() => {
            if !read(file) {
                return None;
            }
            Some(Overlaid { path: file.clone(), text: String::from_utf8(bytes.clone()).ok()? })
        }
        _ => None,
    };
    let overlay =
        inputs.overlay.iter().flatten().cloned().chain(copies).chain(stdin.clone()).filter(|o| read(&o.path)).collect();
    let asked = Asked { ask: Some(served.method), files: asked_files, overlay };
    let within = inputs.timeout;
    let mut answer = servers.served(unit, &spec.id, asked, within)?;
    if served.method == ServedAsk::Formatting {
        return formatting(bound, &answer, (root, cwd), stdin.map(|o| o.text));
    }
    if !whole && !served.method.per_file() {
        let kept = |p: &Path| {
            p.strip_prefix(root)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
                .is_some_and(|r| files.contains(&r) || folders.iter().any(|d| under(d, &r)))
        };
        answer.retain(|f| kept(&f.path));
    }
    let findings = bound.decl().findings.as_deref()?;
    // read line by line, the command line's message is its first line; read as JSON, all of it
    Some(answered(findings, diagnostics(&answer, cwd, !findings.json.is_empty())))
}

/// What a formatting operation's command line gives, from the server's formatted texts (06.155): the text of the
/// one file it read on stdin; else, for an operation that says `findings`, one about each file it would reformat; else
/// the files written formatted. `None` when a file cannot be written.
fn formatting(
    bound: &BoundOp,
    answer: &[ServedFile],
    (root, cwd): (&Path, &Path),
    stdin: Option<String>,
) -> Option<ToolOutput> {
    if let Some(text) = stdin {
        let formatted = answer.iter().find_map(|f| f.formatted.clone());
        return Some(ToolOutput::answer(formatted.unwrap_or(text), None, false));
    }
    let changed = answer.iter().filter_map(|f| Some((f.path.as_path(), f.formatted.as_deref()?)));
    if let Some(findings) = &bound.decl().findings {
        let mut paths: Vec<String> =
            changed.filter_map(|(p, _)| Some(p.strip_prefix(cwd).ok()?.to_string_lossy().into_owned())).collect();
        paths.sort();
        let about = |path| Fields::from([("path".to_owned(), path)]);
        return Some(answered(findings, paths.into_iter().map(about).collect()));
    }
    for (path, text) in changed {
        // a file outside the repository is not the server's
        forge_core::fs::write_within(root, path, text.as_bytes(), forge_core::fs::Mode::Keep).ok()?;
    }
    Some(ToolOutput::answer(String::new(), None, false))
}

/// The files the tool's operation `op` names, one per line of its output (from the run's directory, or absolute);
/// `None` when it does not run.
fn listed(bound: &BoundOp, runner: &ToolRunner<'_>, op: &OpName, inputs: &OpInputs) -> Option<Vec<String>> {
    let lister = bound.sibling(op).ok()?;
    let at =
        OpInputs { cwd: inputs.cwd.clone(), timeout: inputs.timeout, unit: inputs.unit.clone(), ..OpInputs::default() };
    let out = lister.run(runner, &at).output().ok()?;
    Some(out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// The diagnostics of `files`, as a run from `run_dir` (absolute) finds them: those of the files under it, in path then
/// position order; the message is the first line of each, or its `whole`. The word of a diagnostic's level is the protocol's (`error`, `warning`, `information`, `hint`).
fn diagnostics(files: &[ServedFile], run_dir: &Path, whole: bool) -> Vec<Fields> {
    let mut found = Vec::new();
    for f in files {
        let Ok(rel) = f.path.strip_prefix(run_dir) else { continue };
        let path = rel.to_string_lossy();
        found.extend(f.items.iter().map(|d| diagnostic(&path, d)));
    }
    found.sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
    let fields = |d: Diagnostic| {
        let level = match d.severity {
            DiagSeverity::Error => "error",
            DiagSeverity::Warning => "warning",
            DiagSeverity::Info => "information",
            DiagSeverity::Hint => "hint",
        };
        let message = if whole { d.message } else { d.message.lines().next().unwrap_or_default().to_owned() };
        let read = [
            ("path", d.path),
            ("line", d.line.to_string()),
            ("column", d.column.to_string()),
            ("level", level.to_owned()),
            ("code", d.code.unwrap_or_default()),
            ("message", message),
        ];
        read.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    };
    found.into_iter().map(fields).collect()
}

/// A server's answer of these findings: its status is a failure's when one blocks (06.79).
fn answered(findings: &Findings, found: Vec<Fields>) -> ToolOutput {
    let failed = found.iter().any(|fields| findings.severity(fields, 0) == Some(Severity::Error));
    ToolOutput::answer(String::new(), Some(found), failed)
}

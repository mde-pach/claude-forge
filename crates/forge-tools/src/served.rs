//! The served port (06.155): the repository's running servers as every tool run, and every code question of a run,
//! reaches them. forge-services implements it over the running type service and forge-project hands it to the
//! Project's tool table; nothing reaches a server another way. Then an operation a server answers: its diagnostics
//! written as the lines of the command line's output, so the operation's reader reads them as it reads that output,
//! and the exit the command line would have given.

use forge_core::relpath::under;
use std::path::Path;

use forge_core::template;
use forge_core::world::proc::ExitStatus;
use forge_packs::ids::OpName;
use forge_packs::model::support::{Served, ServedAsk};
use forge_sdk::types::{Asked, Match, Overlaid, ServedFile, Verdict};
use serde_json::Value;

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

    /// `asked` of the server `by` in `slot` of the unit's running service, within `within`; `None` when it does
    /// not answer.
    fn served(
        &self,
        unit: &str,
        server: (&str, &str),
        asked: Asked,
        within: std::time::Duration,
    ) -> Option<Vec<ServedFile>>;

    /// The verdict of each of `matches` (a rule's `where`, 04.27) from the server of `lang` in the unit's running
    /// service, waited for while its answers progress within `within` (06.162).
    fn verdicts(
        &self,
        unit: &str,
        lang: &str,
        matches: &[Match],
        within: std::time::Duration,
    ) -> Result<Vec<Verdict>, NoAnswer>;
}

/// What the running server answering `bound`'s operation gives in place of its command line (06.155), asked in
/// the unit `inputs` names. What it is asked of is what the command line would read: the files given and the paths
/// among its arguments (from the run's directory; a folder: its files), else the whole project. A whole-project
/// ask is narrowed to them; a file-by-file ask is given them, a folder's files being those its `files` operation
/// names. A reader's copies are shown to it as their replaced texts. `None`: no server answers it here.
pub(crate) fn ask(bound: &BoundOp, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Option<ToolOutput> {
    let served = bound.decl().served.as_ref()?;
    let servers = runner.servers()?;
    let (unit, cwd) = (inputs.unit.as_deref()?, inputs.cwd.as_deref()?);
    let spec = bound.spec();
    let types = spec.serve.as_ref()?.types.as_ref()?;
    let root = servers.root();
    // an option is refused at load (06.155): only paths reach here
    let selected: Vec<&str> = inputs.files.iter().chain(bound.args()).map(String::as_str).collect();
    let in_repo = |f: &str| forge_core::relpath::relative_to(root, &cwd.join(f));
    let selected: Vec<String> = selected.into_iter().map(in_repo).collect::<Option<_>>()?;
    let (folders, files): (Vec<String>, Vec<String>) = selected.into_iter().partition(|f| root.join(f).is_dir());
    let whole = folders.is_empty() && files.is_empty();
    let asked_files = if served.ask.per_file() {
        let mut asked = files.clone();
        if whole || !folders.is_empty() {
            let named = listed(bound, runner, served.files.as_deref()?, inputs)?;
            let named = named.iter().map(|f| in_repo(f)).collect::<Option<Vec<_>>>()?;
            asked.extend(named.into_iter().filter(|f| whole || folders.iter().any(|d| under(d, f))));
        }
        asked
    } else {
        Vec::new()
    };
    // the files of its language only: the others are not the server's to read
    let watched =
        |p: &str| Path::new(p).extension().and_then(|e| e.to_str()).is_some_and(|e| types.watch.iter().any(|w| w == e));
    let copies = inputs
        .copies
        .iter()
        .flat_map(|c| files.iter().filter_map(|f| Some(Overlaid { path: f.clone(), text: c.text(&root.join(f))? })));
    // what an operation reads on stdin is its file's text
    let stdin = match (&inputs.stdin, files.as_slice()) {
        (Some(bytes), [file]) if bound.decl().stdin => {
            if !watched(file) {
                return None;
            }
            Some(Overlaid { path: file.clone(), text: String::from_utf8(bytes.clone()).ok()? })
        }
        _ => None,
    };
    let overlay = inputs
        .overlay
        .iter()
        .flatten()
        .cloned()
        .chain(copies)
        .chain(stdin.clone())
        .filter(|o| watched(&o.path))
        .collect();
    let asked = Asked { ask: Some(served.ask), files: asked_files, overlay };
    let within = inputs.timeout;
    let mut answer = servers.served(unit, (&spec.server_slot()?, &served.by), asked, within)?;
    if served.ask == ServedAsk::Formatting {
        return formatting(served, &answer, (root, cwd), stdin.map(|o| o.text));
    }
    if !whole && !served.ask.per_file() {
        let kept = |p: &Path| {
            p.strip_prefix(root)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
                .is_some_and(|r| files.contains(&r) || folders.iter().any(|d| under(d, &r)))
        };
        answer.retain(|f| kept(&f.path));
    }
    Some(output(served, &answer, cwd))
}

/// What a formatting operation's command line gives, from the server's formatted texts (06.155): the text of the
/// one file it read on stdin; else with `line`, that line for each file it would reformat (exit 1 when there is one);
/// else the files written formatted. `None` when a file cannot be written.
fn formatting(
    served: &Served,
    answer: &[ServedFile],
    (root, cwd): (&Path, &Path),
    stdin: Option<String>,
) -> Option<ToolOutput> {
    let done = |stdout: String, fails: bool| ToolOutput {
        status: ExitStatus::Exited(i32::from(fails)),
        stdout,
        stderr: String::new(),
    };
    if let Some(text) = stdin {
        let formatted = answer.iter().find_map(|f| f.formatted.clone());
        return Some(done(formatted.unwrap_or(text), false));
    }
    let changed = answer.iter().filter_map(|f| Some((f.path.as_path(), f.formatted.as_deref()?)));
    match &served.line {
        Some(template) => {
            let mut lines: Vec<String> = changed
                .filter_map(|(p, _)| p.strip_prefix(cwd).ok())
                .map(|rel| {
                    let path = rel.to_string_lossy().into_owned();
                    template::render(template, |n| (n == "path").then(|| path.clone())) + "\n"
                })
                .collect();
            lines.sort();
            let fails = !lines.is_empty();
            Some(done(lines.concat(), fails))
        }
        None => {
            for (path, text) in changed {
                // a file outside the repository is not the server's
                path.strip_prefix(root).ok()?;
                forge_core::fs::write_atomic(path, text.as_bytes(), forge_core::fs::Mode::Keep).ok()?;
            }
            Some(done(String::new(), false))
        }
    }
}

/// The files the tool's operation `op` names, one per line of its output (from the run's directory, or absolute);
/// `None` when it does not run.
fn listed(bound: &BoundOp, runner: &ToolRunner<'_>, op: &str, inputs: &OpInputs) -> Option<Vec<String>> {
    let lister = bound.sibling(&OpName::parse(op).ok()?).ok()?;
    let at =
        OpInputs { cwd: inputs.cwd.clone(), timeout: inputs.timeout, unit: inputs.unit.clone(), ..OpInputs::default() };
    let out = lister.run(runner, &at).output().ok()?;
    Some(out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// The output of `served` for `files`, as a run from `run_dir` (absolute) prints it: the diagnostics of the files under
/// it, one line each in path then position order, or the JSON list of the files; exit 1 when one is at a level of
/// `fails`, else 0.
pub fn output(served: &Served, files: &[ServedFile], run_dir: &Path) -> ToolOutput {
    let mut fails = false;
    let mut by_file: Vec<(String, Vec<Values>)> = Vec::new();
    for f in files {
        let Ok(rel) = f.path.strip_prefix(run_dir) else {
            continue;
        };
        let path = rel.to_string_lossy().into_owned();
        let mut diagnostics = Vec::new();
        for d in &f.items {
            let Some(level) = level(served, d) else {
                continue;
            };
            fails |= served.fails.contains(&level);
            let start = &d["range"]["start"];
            let (line, column) =
                (start["line"].as_u64().unwrap_or(0) + 1, start["character"].as_u64().unwrap_or(0) + 1);
            let code = match &d["code"] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            let message = d["message"].as_str().unwrap_or_default().lines().next().unwrap_or_default().to_owned();
            diagnostics.push(Values { path: path.clone(), line, column, level, code, message });
        }
        diagnostics.sort_by_key(|v| (v.line, v.column));
        by_file.push((path, diagnostics));
    }
    by_file.sort_by(|a, b| a.0.cmp(&b.0));
    let stdout = match (&served.line, &served.json) {
        (Some(template), _) => by_file
            .iter()
            .flat_map(|(_, ds)| ds.iter().map(|v| template::render(template, |n| v.get(n)) + "\n"))
            .collect(),
        (None, Some(json)) => {
            let files = by_file.iter().map(|(path, ds)| {
                let diagnostics: Vec<Value> = ds.iter().map(|v| filled(&json.diagnostic, &|n| v.get(n), &[])).collect();
                match &json.file {
                    Some(file) => vec![filled(file, &|n| (n == "path").then(|| path.clone()), &diagnostics)],
                    None => diagnostics,
                }
            });
            Value::Array(files.flatten().collect()).to_string()
        }
        (None, None) => String::new(),
    };
    ToolOutput { status: ExitStatus::Exited(i32::from(fails)), stdout, stderr: String::new() }
}

/// One diagnostic's placeholders.
struct Values {
    path: String,
    line: u64,
    column: u64,
    level: String,
    code: String,
    message: String,
}

impl Values {
    fn get(&self, name: &str) -> Option<String> {
        Some(match name {
            "path" => self.path.clone(),
            "line" => self.line.to_string(),
            "column" => self.column.to_string(),
            "level" => self.level.clone(),
            "code" => self.code.clone(),
            "message" => self.message.clone(),
            _ => return None,
        })
    }
}

/// A JSON template filled: each string rendered (one that is only a placeholder with a whole number is that
/// number), and in a list, an item `"{diagnostics}"` replaced by `diagnostics`.
fn filled(t: &Value, value: &dyn Fn(&str) -> Option<String>, diagnostics: &[Value]) -> Value {
    match t {
        Value::String(s) => {
            let lone = s.strip_prefix('{').and_then(|r| r.strip_suffix('}')).filter(|n| !n.contains(['{', '}']));
            match lone.and_then(value) {
                Some(v) => v.parse::<i64>().map_or(Value::String(v), Value::from),
                None => Value::String(template::render(s, value)),
            }
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .flat_map(|i| match i.as_str() {
                    Some("{diagnostics}") => diagnostics.to_vec(),
                    _ => vec![filled(i, value, diagnostics)],
                })
                .collect(),
        ),
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), filled(v, value, diagnostics))).collect()),
        other => other.clone(),
    }
}

/// A diagnostic's level word: its severity's, else `*`'s (a diagnostic with no severity is an error, as LSP says);
/// `None`: the command line does not print it.
fn level(served: &Served, d: &Value) -> Option<String> {
    let severity = d["severity"].as_u64().unwrap_or(1).to_string();
    served.levels.get(&severity).or_else(|| served.levels.get("*")).cloned()
}

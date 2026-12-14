//! An operation a server answers (06.155): its diagnostics written as the lines of the command line's output, so the
//! operation's reader reads them as it reads that output, and the exit the command line would have given.

use std::path::Path;
use std::time::Duration;

use forge_core::template;
use forge_core::world::proc::ExitStatus;
use forge_packs::ids::OpName;
use forge_packs::model::support::Served;
use forge_sdk::types::{Asked, ServedFile};
use serde_json::Value;

use crate::ops::{BoundOp, OpInputs, OpOutcome};
use crate::output::ToolOutput;
use crate::runner::ToolRunner;

/// How long a server may take when the run gives no timeout.
const ASK_LIMIT: Duration = Duration::from_secs(60);

/// What the running server answering `bound`'s operation gives in place of its command line (06.155): asked in
/// the unit `inputs` names, of the files given (relative to the run's directory, or absolute in the repository),
/// or of the whole project, or of the files its `files` operation names. `None`: no server answers it here.
pub(crate) fn ask(bound: &BoundOp, runner: &ToolRunner<'_>, inputs: &OpInputs) -> Option<ToolOutput> {
    let served = bound.decl().served.as_ref()?;
    let servers = runner.servers()?;
    let (unit, cwd) = (inputs.unit.as_deref()?, inputs.cwd.as_deref()?);
    if !bound.args().is_empty() {
        return None;
    }
    let spec = bound.spec();
    let types = spec.serve.as_ref()?.types.as_ref()?;
    let root = servers.root();
    // a file outside the repository (a copy Forge made) is not the server's to read
    let in_repo = |f: &str| cwd.join(f).strip_prefix(root).ok().map(|r| r.to_string_lossy().into_owned());
    let files: Vec<String> = match (served.ask.per_file(), inputs.files.is_empty()) {
        (false, true) => Vec::new(),
        (false, false) => return None,
        (true, false) => inputs.files.iter().map(|f| in_repo(f)).collect::<Option<_>>()?,
        (true, true) => listed(bound, runner, served.files.as_deref()?, inputs)?
            .iter()
            .map(|f| in_repo(f))
            .collect::<Option<_>>()?,
    };
    // the files of its language only: the others are not the server's to read
    let watched =
        |p: &str| Path::new(p).extension().and_then(|e| e.to_str()).is_some_and(|e| types.watch.iter().any(|w| w == e));
    let overlay = inputs.overlay.iter().flatten().filter(|o| watched(&o.path)).cloned().collect();
    let asked = Asked { ask: Some(served.ask), files, overlay };
    let within = inputs.timeout.unwrap_or(ASK_LIMIT);
    let answer = servers.served(unit, (&spec.server_slot()?, &served.by), asked, within)?;
    Some(output(served, &answer, cwd))
}

/// The files the tool's operation `op` names, one per line of its output (from the run's directory, or absolute);
/// `None` when it does not run.
fn listed(bound: &BoundOp, runner: &ToolRunner<'_>, op: &str, inputs: &OpInputs) -> Option<Vec<String>> {
    let lister = bound.sibling(&OpName::parse(op).ok()?).ok()?;
    let at =
        OpInputs { cwd: inputs.cwd.clone(), timeout: inputs.timeout, unit: inputs.unit.clone(), ..OpInputs::default() };
    let OpOutcome::Ran(out) = lister.run(runner, &at) else {
        return None;
    };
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
                filled(&json.file, &|n| (n == "path").then(|| path.clone()), &diagnostics)
            });
            Value::Array(files.collect()).to_string()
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

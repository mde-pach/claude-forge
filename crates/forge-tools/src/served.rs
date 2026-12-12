//! An operation a server answers (06.155): its diagnostics written as the lines of the command line's output, so the
//! operation's reader reads them as it reads that output, and the exit the command line would have given.

use std::path::Path;

use forge_core::template;
use forge_core::world::proc::ExitStatus;
use forge_packs::model::support::Served;
use forge_sdk::types::ServedFile;
use serde_json::Value;

use crate::output::ToolOutput;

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

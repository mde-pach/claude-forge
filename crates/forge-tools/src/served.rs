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
/// it, one line each, in path then position order; exit 1 when one is at a level of `fails`, else 0.
pub fn output(served: &Served, files: &[ServedFile], run_dir: &Path) -> ToolOutput {
    let mut lines: Vec<((String, u64, u64), String)> = Vec::new();
    let mut fails = false;
    for f in files {
        let Ok(rel) = f.path.strip_prefix(run_dir) else {
            continue;
        };
        let path = rel.to_string_lossy().into_owned();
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
            let text = template::render(&served.line, |name| match name {
                "path" => Some(path.clone()),
                "line" => Some(line.to_string()),
                "column" => Some(column.to_string()),
                "level" => Some(level.clone()),
                "code" => Some(code.clone()),
                "message" => Some(message.clone()),
                _ => None,
            });
            lines.push(((path.clone(), line, column), text));
        }
    }
    lines.sort();
    let stdout = lines.into_iter().map(|(_, l)| l + "\n").collect();
    ToolOutput { status: ExitStatus::Exited(i32::from(fails)), stdout, stderr: String::new() }
}

/// A diagnostic's level word: its severity's, else `*`'s (a diagnostic with no severity is an error, as LSP says);
/// `None`: the command line does not print it.
fn level(served: &Served, d: &Value) -> Option<String> {
    let severity = d["severity"].as_u64().unwrap_or(1).to_string();
    served.levels.get(&severity).or_else(|| served.levels.get("*")).cloned()
}

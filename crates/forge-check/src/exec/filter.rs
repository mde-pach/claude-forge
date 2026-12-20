//! A `format_stdin` filter (04.76): the formatter reading a file's text on its standard input and printing it
//! formatted (a tool's `format` operation, through forge-tools' formatters, or a shell command), as `{file}` would be. Runs use it on base copies (08.13); a filter that cannot run, fails or prints
//! nothing gives `None`, and the plain comparison applies.

use forge_core::world::proc::{ExitStatus, Invocation};
use forge_packs::model::items::Action;
use forge_tools::format::{Covering, Format, Formatters};

use super::{Exec, Job, shell};

/// `text`, the content of `path` (repository-relative), formatted by `action` as the formatter would format `path`.
pub(crate) fn format_copy(exec: &Exec<'_>, job: &Job<'_>, action: &Action, path: &str, text: &[u8]) -> Option<Vec<u8>> {
    let timeout = exec.timeout(exec.policy.default_timeout).ok()?;
    let files = [path.to_owned()];
    let out = match action {
        // A tool's filter is its `format` operation, run by forge-tools' formatters (bytes in, bytes out).
        Action::Tool { tool, .. } => {
            let resolved = exec.tools.resolve(&job.unit.dir, tool).ok()?;
            let covering = Covering {
                tool: resolved,
                dir: exec.unit_dir(&job.unit.dir),
                unit: job.unit.dir.clone(),
                covers: Box::new(|_: &str| true),
            };
            let formatters = Formatters::new(exec.tools.specs(), exec.tools.runner(), vec![covering]);
            let out = formatters.format(text, path);
            // Unchanged bytes are what a failing filter gives too: the plain comparison applies.
            if out == text {
                return None;
            }
            out
        }
        Action::Shell { script, tools, settings } => {
            let line = shell::expand(exec, job, &shell::Script { text: script, tools, settings }, &files).ok()?;
            let path_var = shell::tool_path(exec, job, tools).ok()?;
            let inv = Invocation::new("sh")
                .arg("-c")
                .arg(&line)
                .cwd(exec.unit_dir(&job.unit.dir))
                .env("PATH", path_var)
                .stdin(text.to_vec())
                .timeout(timeout);
            match exec.world.proc.run(&inv) {
                Ok(out) if out.status == ExitStatus::Exited(0) => out.stdout,
                _ => return None,
            }
        }
        Action::Function { .. } | Action::Extension { .. } => return None,
    };
    (!out.is_empty() || text.is_empty()).then_some(out)
}

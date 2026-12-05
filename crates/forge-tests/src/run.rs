//! `Forge`: one run of the binary under test in a project's sandbox; `Run`: what it did, with assertions.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::process::Running;
use crate::project::Project;
use crate::terminal::Terminal;

/// One command to run: `claude-forge <args>` with the project's isolated environment.
///
/// ```ignore
/// p.forge_cmd().args(["check", "--json"]).env("FORGE_TIMINGS", "1").run().exit(1);
/// ```
#[must_use = "a Forge command does nothing until .run()"]
pub struct Forge<'p> {
    project: &'p Project,
    args: Vec<OsString>,
    env: Vec<(String, Option<String>)>,
    stdin: Option<Vec<u8>>,
    cwd: PathBuf,
    name: &'static str,
}

impl<'p> Forge<'p> {
    pub(crate) fn new(project: &'p Project) -> Self {
        Forge {
            project,
            args: Vec::new(),
            env: Vec::new(),
            stdin: None,
            cwd: project.root().to_path_buf(),
            name: "claude-forge",
        }
    }

    /// Appends one argument.
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Appends arguments.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets a variable for this run (over the sandbox's).
    pub fn env(mut self, key: &str, value: impl Into<String>) -> Self {
        self.env.push((key.to_string(), Some(value.into())));
        self
    }

    /// Removes a variable the sandbox sets.
    pub fn env_remove(mut self, key: &str) -> Self {
        self.env.push((key.to_string(), None));
        self
    }

    /// Run as from an agent's command (`CLAUDECODE=1`, spec 11.31).
    pub fn from_agent(self) -> Self {
        self.env("CLAUDECODE", "1")
    }

    /// Bytes on stdin (otherwise stdin is empty).
    pub fn stdin(mut self, input: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(input.into());
        self
    }

    /// Runs in `rel` below the project root (default: the root).
    pub fn cwd(mut self, rel: &str) -> Self {
        self.cwd = self.project.path(rel);
        self
    }

    /// Runs in an absolute directory.
    pub fn in_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = dir.into();
        self
    }

    /// Invokes the binary as `forge` (a symlink on the sandbox's PATH) instead of `claude-forge`.
    pub fn as_forge(mut self) -> Self {
        self.name = "forge";
        self
    }

    /// Runs the command and waits for it.
    pub fn run(self) -> Run {
        let (cmd, shown) = self.command();
        run_command(cmd, self.stdin, shown)
    }

    /// Starts the command in the background, its output captured: interrupt it, wait for a marker, then
    /// [`Running::finish`]. Killed when dropped.
    pub fn spawn(self) -> Running {
        let (cmd, shown) = self.command();
        Running::start(cmd, self.stdin, shown)
    }

    /// Starts the command under a pseudo-terminal (its stdin, stdout and stderr are the terminal), to answer its
    /// questions with [`Terminal::answer`]. Stdin bytes set with [`Forge::stdin`] are not used.
    pub fn terminal(self) -> Terminal {
        let shown = self.shown();
        let mut env: Vec<(String, String)> = self.project.base_env();
        for (k, v) in &self.env {
            env.retain(|(key, _)| key != k);
            if let Some(v) = v {
                env.push((k.clone(), v.clone()));
            }
        }
        Terminal::start(
            &self.project.sandbox_bin().join(self.name),
            &self.args,
            &self.cwd,
            &env,
            shown,
        )
    }

    fn shown(&self) -> String {
        format!(
            "{} {}",
            self.name,
            self.args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        )
    }

    /// The process to start, with the sandbox's environment and this command's variables, and how it is shown.
    fn command(&self) -> (Command, String) {
        let program = self.project.sandbox_bin().join(self.name);
        let mut cmd = Command::new(&program);
        cmd.args(&self.args).current_dir(&self.cwd).env_clear();
        for (k, v) in self.project.base_env() {
            cmd.env(k, v);
        }
        for (k, v) in &self.env {
            match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }
        (cmd, self.shown())
    }
}

/// Runs `cmd` with `stdin` (empty when None) and captures everything.
pub(crate) fn run_command(mut cmd: Command, stdin: Option<Vec<u8>>, shown: String) -> Run {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
    let input = stdin.unwrap_or_default();
    let mut pipe = child.stdin.take();
    // A thread writes stdin, so a child that writes before reading cannot deadlock against us.
    let writer = std::thread::spawn(move || {
        if let Some(pipe) = pipe.as_mut() {
            // A child that exits without reading its stdin closes the pipe: not an error of the test.
            let _ = pipe.write_all(&input);
        }
    });
    let output = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("cannot wait for `{shown}`: {e}"));
    let _ = writer.join();
    Run {
        command: shown,
        code: exit_code(output.status),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

#[cfg(unix)]
pub(crate) fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

#[cfg(not(unix))]
pub(crate) fn exit_code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(-1)
}

/// What one run did: its exit code (128 + the signal when killed), stdout and stderr.
///
/// Every assertion panics with the whole run shown, and returns `&Self` so assertions chain.
#[derive(Clone)]
pub struct Run {
    /// The command line, as shown in failures.
    pub command: String,
    /// The exit code.
    pub code: i32,
    /// Everything on stdout.
    pub stdout: String,
    /// Everything on stderr.
    pub stderr: String,
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` exited {}\n--- stdout\n{}\n--- stderr\n{}",
            self.command, self.code, self.stdout, self.stderr
        )
    }
}

impl Run {
    #[track_caller]
    fn fail(&self, what: &str) -> ! {
        panic!("{what}\n{self:?}")
    }

    /// Asserts exit code 0.
    #[track_caller]
    pub fn success(&self) -> &Self {
        self.exit(0)
    }

    /// Asserts the exit code.
    #[track_caller]
    pub fn exit(&self, code: i32) -> &Self {
        if self.code != code {
            self.fail(&format!("expected exit {code}, got {}", self.code));
        }
        self
    }

    /// Asserts stdout contains `text`.
    #[track_caller]
    pub fn stdout_has(&self, text: &str) -> &Self {
        if !self.stdout.contains(text) {
            self.fail(&format!("stdout lacks {text:?}"));
        }
        self
    }

    /// Asserts stdout does not contain `text`.
    #[track_caller]
    pub fn stdout_lacks(&self, text: &str) -> &Self {
        if self.stdout.contains(text) {
            self.fail(&format!("stdout has {text:?}"));
        }
        self
    }

    /// Asserts stderr contains `text`.
    #[track_caller]
    pub fn stderr_has(&self, text: &str) -> &Self {
        if !self.stderr.contains(text) {
            self.fail(&format!("stderr lacks {text:?}"));
        }
        self
    }

    /// Asserts stderr does not contain `text`.
    #[track_caller]
    pub fn stderr_lacks(&self, text: &str) -> &Self {
        if self.stderr.contains(text) {
            self.fail(&format!("stderr has {text:?}"));
        }
        self
    }

    /// Asserts stdout is empty.
    #[track_caller]
    pub fn stdout_empty(&self) -> &Self {
        if !self.stdout.trim().is_empty() {
            self.fail("stdout is not empty");
        }
        self
    }

    /// Asserts stderr is empty.
    #[track_caller]
    pub fn stderr_empty(&self) -> &Self {
        if !self.stderr.trim().is_empty() {
            self.fail("stderr is not empty");
        }
        self
    }

    /// Asserts every stderr line starts with `forge: ` (spec 11.14).
    #[track_caller]
    pub fn stderr_lines_prefixed(&self) -> &Self {
        if let Some(line) = self.stderr.lines().find(|l| !l.starts_with("forge: ")) {
            self.fail(&format!("stderr line without `forge: `: {line:?}"));
        }
        self
    }

    /// stdout parsed as one JSON value.
    #[track_caller]
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| self.fail(&format!("stdout is not JSON: {e}")))
    }

    /// stdout parsed as JSON lines (blank lines skipped); a stdout holding one JSON array gives its elements.
    #[track_caller]
    pub fn json_lines(&self) -> Vec<Value> {
        parse_json_lines(&self.stdout).unwrap_or_else(|e| self.fail(&e))
    }

    /// `findings` of a `forge check --json` report (spec 11.27).
    #[track_caller]
    pub fn findings(&self) -> Vec<Value> {
        array_at(&self.json(), "findings")
    }

    /// The section `key` of a `--json` report (11 "Report sections"); `null` when absent.
    #[track_caller]
    pub fn section(&self, key: &str) -> Value {
        self.json().get(key).cloned().unwrap_or(Value::Null)
    }

    /// `notes` of a `--json` report (`forge check`, `forge status`).
    #[track_caller]
    pub fn notes(&self) -> Vec<Value> {
        array_at(&self.json(), "notes")
    }

    /// The findings of rule `rule`.
    #[track_caller]
    pub fn findings_of(&self, rule: &str) -> Vec<Value> {
        self.findings()
            .into_iter()
            .filter(|f| f["rule"] == rule)
            .collect()
    }

    /// Asserts a finding of `rule` is in the JSON report.
    #[track_caller]
    pub fn has_finding(&self, rule: &str) -> &Self {
        if self.findings_of(rule).is_empty() {
            self.fail(&format!("no finding of {rule}"));
        }
        self
    }

    /// Asserts a finding of `rule` at `path` is in the JSON report.
    #[track_caller]
    pub fn has_finding_at(&self, rule: &str, path: &str) -> &Self {
        if !self.findings_of(rule).iter().any(|f| f["path"] == path) {
            self.fail(&format!("no finding of {rule} at {path}"));
        }
        self
    }

    /// Asserts no finding of `rule` is in the JSON report.
    #[track_caller]
    pub fn no_finding(&self, rule: &str) -> &Self {
        if !self.findings_of(rule).is_empty() {
            self.fail(&format!("a finding of {rule}"));
        }
        self
    }

    /// Asserts a note of `kind` (spec 11.6) is in the JSON report.
    #[track_caller]
    pub fn has_note(&self, kind: &str) -> &Self {
        if !self.notes().iter().any(|n| n["kind"] == kind) {
            self.fail(&format!("no note of kind {kind}"));
        }
        self
    }

    /// Asserts a note of `kind` whose text contains `text` is in the JSON report.
    #[track_caller]
    pub fn has_note_with(&self, kind: &str, text: &str) -> &Self {
        if !self
            .notes()
            .iter()
            .any(|n| n["kind"] == kind && n["text"].as_str().is_some_and(|t| t.contains(text)))
        {
            self.fail(&format!("no note of kind {kind} with {text:?}"));
        }
        self
    }

    /// Asserts the rule ran (it is in `ran`, spec 11.27).
    #[track_caller]
    pub fn ran(&self, rule: &str) -> &Self {
        if !array_at(&self.json(), "ran").iter().any(|r| r == rule) {
            self.fail(&format!("{rule} is not in `ran`"));
        }
        self
    }
}

/// `value[key]` as an array (empty when absent).
pub fn array_at(value: &Value, key: &str) -> Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// JSON lines, or one JSON array, as values.
pub fn parse_json_lines(text: &str) -> Result<Vec<Value>, String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('[')
        && let Ok(Value::Array(items)) = serde_json::from_str(trimmed)
    {
        return Ok(items);
    }
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(|e| format!("not a JSON line ({e}): {l}")))
        .collect()
}

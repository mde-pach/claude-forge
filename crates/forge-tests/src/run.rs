//! `Forge`: one command in a project's sandbox (the binary under test, git, a shell, any program); `Run`: what it
//! did, with assertions.

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::process::Running;
use crate::project::Project;
use crate::terminal::Terminal;

/// One command to run in a project's sandbox: the sandbox's environment only (the test process's is not
/// inherited), this command's variables over it. [`Project::forge_cmd`] is `claude-forge`; [`Project::program`]
/// any other program.
///
/// ```ignore
/// p.forge_cmd().args(["check", "--json"]).env("FORGE_EDIT_TYPECHECK", "never").run().exit(1);
/// ```
#[must_use = "a command does nothing until .run()"]
pub struct Forge<'p> {
    project: &'p Project,
    program: PathBuf,
    args: Vec<OsString>,
    env: Vec<(String, Option<String>)>,
    stdin: Option<Vec<u8>>,
    cwd: PathBuf,
}

impl<'p> Forge<'p> {
    pub(crate) fn new(project: &'p Project, program: PathBuf) -> Self {
        Forge { project, program, args: Vec::new(), env: Vec::new(), stdin: None, cwd: project.root().to_path_buf() }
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

    /// Sets (`Some`) or removes (`None`) each variable, in order.
    pub(crate) fn envs(mut self, env: &[(String, Option<String>)]) -> Self {
        self.env.extend(env.iter().cloned());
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
        self.program = self.project.sandbox_bin().join("forge");
        self
    }

    /// Runs the command and waits for it.
    pub fn run(self) -> Run {
        let (cmd, shown, stdin) = self.into_command();
        run_command(cmd, stdin, shown)
    }

    /// Starts the command in the background, its output captured: interrupt it, wait for a marker, then
    /// [`Running::finish`]. Killed when dropped.
    pub fn spawn(self) -> Running {
        let (cmd, shown, stdin) = self.into_command();
        Running::start(cmd, stdin, shown)
    }

    /// Starts the command under a pseudo-terminal (its stdin, stdout and stderr are the terminal), to answer its
    /// questions with [`Terminal::answer`]. Stdin bytes set with [`Forge::stdin`] are not used.
    pub fn terminal(self) -> Terminal {
        Terminal::start(&self.program, &self.args, &self.cwd, &self.environment(), self.shown())
    }

    fn shown(&self) -> String {
        let name = self.program.file_name().unwrap_or(self.program.as_os_str());
        std::iter::once(name)
            .chain(self.args.iter().map(OsString::as_os_str))
            .map(|a| a.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The sandbox's environment with this command's variables over it.
    fn environment(&self) -> Vec<(String, String)> {
        let mut env = self.project.base_env();
        for (k, v) in &self.env {
            env.retain(|(key, _)| key != k);
            if let Some(v) = v {
                env.push((k.clone(), v.clone()));
            }
        }
        env
    }

    /// The process to start, how it is shown, and its stdin: for running it away from the project (another thread).
    pub(crate) fn into_command(self) -> (Command, String, Option<Vec<u8>>) {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).current_dir(&self.cwd).env_clear().envs(self.environment());
        (cmd, self.shown(), self.stdin)
    }
}

/// Runs `cmd` with `stdin` (empty when None) and captures everything.
pub(crate) fn run_command(mut cmd: Command, stdin: Option<Vec<u8>>, shown: String) -> Run {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
    let input = stdin.unwrap_or_default();
    let mut pipe = child.stdin.take();
    // A thread writes stdin, so a child that writes before reading cannot deadlock against us.
    let writer = std::thread::spawn(move || {
        if let Some(pipe) = pipe.as_mut() {
            // A child that exits without reading its stdin closes the pipe: not an error of the test.
            let _ = pipe.write_all(&input);
        }
    });
    let output = child.wait_with_output().unwrap_or_else(|e| panic!("cannot wait for `{shown}`: {e}"));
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
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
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
        write!(f, "`{}` exited {}\n--- stdout\n{}\n--- stderr\n{}", self.command, self.code, self.stdout, self.stderr)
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
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| self.fail(&format!("stdout is not JSON: {e}")))
    }

    /// stdout parsed as JSON lines (blank lines skipped).
    #[track_caller]
    pub fn json_lines(&self) -> Vec<Value> {
        parse_json_lines(&self.stdout).unwrap_or_else(|e| self.fail(&e))
    }

    /// The load issues (severity `error`) of a `forge pack validate --json` run (02.61).
    #[track_caller]
    pub fn load_issues(&self) -> Vec<Value> {
        self.json_lines().into_iter().filter(|i| i["severity"] == "error").collect()
    }

    /// `findings` of a `forge check --json` report (spec 11.27).
    #[track_caller]
    pub fn findings(&self) -> Vec<Value> {
        array_at(&self.json(), "findings")
    }

    /// `notes` of a `--json` report (`forge check`, `forge status`).
    #[track_caller]
    pub fn notes(&self) -> Vec<Value> {
        array_at(&self.json(), "notes")
    }

    /// The findings of rule `rule`.
    #[track_caller]
    pub fn findings_of(&self, rule: &str) -> Vec<Value> {
        self.findings().into_iter().filter(|f| f["rule"] == rule).collect()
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

    /// Asserts a note of `kind` whose text contains `text` is in the JSON report.
    #[track_caller]
    pub fn has_note_with(&self, kind: &str, text: &str) -> &Self {
        if !self.notes().iter().any(|n| n["kind"] == kind && n["text"].as_str().is_some_and(|t| t.contains(text))) {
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

    /// Asserts the rule did not run (it is not in `ran`, spec 11.27).
    #[track_caller]
    pub fn not_ran(&self, rule: &str) -> &Self {
        if array_at(&self.json(), "ran").iter().any(|r| r == rule) {
            self.fail(&format!("{rule} is in `ran`"));
        }
        self
    }

    /// stdout and stderr together, for a message whose stream the spec leaves open.
    pub fn output(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }

    /// The sorted paths of `rule`'s findings.
    #[track_caller]
    pub fn finding_paths(&self, rule: &str) -> Vec<String> {
        let mut paths: Vec<String> =
            self.findings_of(rule).iter().map(|f| f["path"].as_str().unwrap_or_default().to_owned()).collect();
        paths.sort();
        paths
    }

    /// The messages of `rule`'s findings, in report order.
    #[track_caller]
    pub fn finding_messages(&self, rule: &str) -> Vec<String> {
        self.findings_of(rule).iter().map(|f| f["message"].as_str().unwrap_or_default().to_owned()).collect()
    }

    /// Asserts `forge pack test --json` (02.67) has cases of `item` and every one passed.
    #[track_caller]
    pub fn assert_cases_pass(&self, item: &str) -> &Self {
        let cases: Vec<Value> = self.json_lines().into_iter().filter(|c| c["item"] == item).collect();
        if cases.is_empty() {
            self.fail(&format!("no case of {item}"));
        }
        let failed: Vec<&Value> = cases.iter().filter(|c| c["outcome"] != "pass").collect();
        if !failed.is_empty() {
            self.fail(&format!("failing cases of {item}: {failed:#?}"));
        }
        self
    }
}

/// `value[key]` as an array (empty when absent).
pub fn array_at(value: &Value, key: &str) -> Vec<Value> {
    value.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// JSON lines, or one JSON array, as values.
pub fn parse_json_lines(text: &str) -> Result<Vec<Value>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(|e| format!("not a JSON line ({e}): {l}")))
        .collect()
}

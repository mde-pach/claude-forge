//! `Forge`: one command in a project's sandbox (the binary under test, git, a shell, any program); `Run`: what it
//! did, with assertions.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

use crate::process::Running;
use crate::project::Project;
use crate::report::note_texts;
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
    stdin: Vec<u8>,
    cwd: PathBuf,
}

impl<'p> Forge<'p> {
    pub(crate) fn new(project: &'p Project, program: PathBuf) -> Self {
        Forge {
            project,
            program,
            args: Vec::new(),
            env: Vec::new(),
            stdin: Vec::new(),
            cwd: project.root().to_path_buf(),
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
        self.stdin = input.into();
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
        // `forge pack test` uses the shared cache's test projects, which a pack run may clear.
        let _in_use = (self.args.len() > 1 && self.args[0] == "pack" && self.args[1] == "test")
            .then(crate::pack_test::use_projects);
        let (cmd, shown, stdin) = self.into_command();
        Running::start(cmd, stdin, shown).wait()
    }

    /// Starts the command in the background, its output captured: interrupt it, wait for a marker, then
    /// [`Running::finish`]. Ended when dropped.
    pub fn spawn(self) -> Running {
        let (cmd, shown, stdin) = self.into_command();
        Running::start(cmd, stdin, shown)
    }

    /// Starts the command under a pseudo-terminal (its stdin, stdout and stderr are the terminal), to answer its
    /// questions ([`Terminal::expect`], [`Terminal::press`]). Stdin bytes set with [`Forge::stdin`] are not used.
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
    pub(crate) fn into_command(self) -> (Command, String, Vec<u8>) {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).current_dir(&self.cwd).env_clear().envs(self.environment());
        (cmd, self.shown(), self.stdin)
    }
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
        if !note_texts(self, kind).iter().any(|t| t.contains(text)) {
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

    /// [`Run::finding_messages`], sorted: for findings whose order is not what the test shows.
    #[track_caller]
    pub fn sorted_messages(&self, rule: &str) -> Vec<String> {
        let mut messages = self.finding_messages(rule);
        messages.sort();
        messages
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

/// JSON lines as values.
pub fn parse_json_lines(text: &str) -> Result<Vec<Value>, String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(|e| format!("not a JSON line ({e}): {l}")))
        .collect()
}

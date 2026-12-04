//! What the hooks ask the checker (forge-check): the edit-time run, the Stop run, and the
//! test-edit rules. The CLI wires the real checker in; [`NoChecker`] answers nothing.

use std::path::Path;

use forge_core::Report;

/// How a Stop run went (forge-check's `Status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopStatus {
    Pass,
    Fail,
    /// Advice was the only finding.
    AdviceOnly,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopOutcome {
    pub report: Report,
    pub status: StopStatus,
}

impl StopOutcome {
    pub fn pass() -> StopOutcome {
        StopOutcome {
            report: Report::default(),
            status: StopStatus::Pass,
        }
    }
}

/// A test-edit rule (`forge_test_edits`) whose scope holds a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestEditRule {
    pub id: String,
    /// The question a reviewer answers when nobody can.
    pub review: Option<String>,
}

/// A pack's rules file (forge-render's rules files) as the packs active now give it: its path,
/// its pack and its items as the agent reads them (no frontmatter, no introduction), and what
/// the file in the repository (written at apply, what the agent was given) holds that is no
/// longer true.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PackContextNow {
    pub path: String,
    pub pack: String,
    pub text: String,
    /// Items of the file in the repository whose `when` no longer holds.
    #[serde(default)]
    pub gone: Vec<String>,
    /// The pack is no longer active, but the repository has its rules file.
    #[serde(default)]
    pub inactive: bool,
}

/// A test (or test support code) of a file: its key and its fingerprint (forge-check's
/// `builtins::tests::Block`). Support code is keyed `support:<name>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestBlock {
    pub key: String,
    pub print: String,
}

/// The checker, as the hooks use it. Every method is called on the repository root.
/// A failure of the checker itself must come back as notes, never as failing findings.
pub trait Checker {
    /// After an edit (PostToolUse): `files` (repository-relative) changed, against the turn
    /// snapshot when there is one (else HEAD). Forge's `check_files(files, snapshot, PostEdit)`.
    fn post_edit(&self, root: &Path, files: &[String], snapshot: Option<&Path>) -> Report;

    /// After an edit, of files the agent wrote outside the repository, copied into the mirror
    /// `root` (§8.6): as [`Checker::post_edit`], a missing tool being installed. `scratch`: the
    /// files are the agent's scratch, which only the rules with `scope.scratch` judge.
    fn post_edit_outside(&self, root: &Path, files: &[String], scratch: bool) -> Report {
        let _ = scratch;
        self.post_edit(root, files, None)
    }

    /// At Stop: what changed during the turn (`snapshot`), or every uncommitted change when there
    /// is no snapshot. Forge's `check(Turn(snapshot) | Changed, Stop)`.
    fn stop(&self, root: &Path, snapshot: Option<&Path>) -> StopOutcome;

    /// The test-edit rule whose scope holds `path`, if any.
    fn test_edit_rule(&self, root: &Path, path: &str) -> Option<TestEditRule>;

    /// The tests of a file's text.
    fn test_blocks(&self, path: &str, source: &str) -> Vec<TestBlock>;

    /// The rules files the packs active now give, as the repository is (a pack may have become
    /// active since `forge apply`: packaging files created during the session), and what the
    /// repository's rules files hold that no longer holds (see [`PackContextNow`]).
    fn rules_context(&self, _root: &Path) -> Vec<PackContextNow> {
        Vec::new()
    }
}

/// No checks: the hooks that need the checker stay silent.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoChecker;

impl Checker for NoChecker {
    fn post_edit(&self, _: &Path, _: &[String], _: Option<&Path>) -> Report {
        Report::default()
    }

    fn stop(&self, _: &Path, _: Option<&Path>) -> StopOutcome {
        StopOutcome::pass()
    }

    fn test_edit_rule(&self, _: &Path, _: &str) -> Option<TestEditRule> {
        None
    }

    fn test_blocks(&self, _: &str, _: &str) -> Vec<TestBlock> {
        Vec::new()
    }
}

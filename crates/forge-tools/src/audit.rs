//! Audits (06.104–06.113): whether the project's tool, as configured, reports what a rule expects. This module
//! types the `audit` section and judges a run's results into an [`AuditStatus`]; writing the tests into the
//! rule's scope and removing them is the caller's (forge-apply / forge-app), as it is a project write.

use forge_core::ids::ToolId;
use forge_core::output::Severity;
pub use forge_packs::model::tool_audit::{
    Applies, Audit, AuditReport, AuditSkip, CodeAt, Effective, EffectiveText, Example, Sources,
};
use serde::Serialize;

use crate::ops::{OpOutcome, Refusal};
use crate::output::ToolOutput;
use crate::read::Hit;
use crate::resolve::Unavailable;

/// The skip of an audit's report a hit matches, if any.
pub fn skip_for<'a>(report: &'a AuditReport, hit: &Hit) -> Option<&'a AuditSkip> {
    report.skip_for(|on| forge_core::template::render(on, |n| Some(hit.fields.get(n).cloned().unwrap_or_default())))
}

// ---------------------------------------------------------------------------------------------------------------
// Judging

/// An audit's outcome in one unit (06.111).
/// Its word is its lowercase name; the variants go from best to worst (a rule shows its units' worst).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, strum::IntoStaticStr, Serialize)]
#[strum(serialize_all = "lowercase")]
#[serde(tag = "status", content = "why", rename_all = "lowercase")]
pub enum AuditStatus {
    /// The tool reports what the rule expects.
    Satisfied,
    /// The audit could not tell; the text says why.
    Skipped(String),
    /// The installed release cannot be audited (06.107).
    Unavailable(String),
    /// It does not; the text says how.
    Unsatisfied(String),
}

impl AuditStatus {
    /// Its word.
    pub fn word(&self) -> &'static str {
        self.into()
    }

    /// Why, when it is not satisfied.
    pub fn why(&self) -> Option<&str> {
        match self {
            AuditStatus::Satisfied => None,
            AuditStatus::Skipped(why) | AuditStatus::Unavailable(why) | AuditStatus::Unsatisfied(why) => Some(why),
        }
    }

    /// The status when the tool is unavailable (06.106).
    pub fn of_unavailable(u: &Unavailable) -> AuditStatus {
        AuditStatus::Skipped(u.to_string())
    }

    /// The status when the audit's operation is refused (06.106, 06.107).
    pub fn of_refusal(r: &Refusal) -> AuditStatus {
        match r {
            Refusal::Unavailable(u) => AuditStatus::of_unavailable(u),
            other => AuditStatus::Unavailable(other.to_string()),
        }
    }

    /// Output that cannot be read (06.110): its first line.
    pub fn unreadable(tool: &ToolId, output: &str) -> AuditStatus {
        let first = output.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("it printed nothing");
        AuditStatus::Skipped(format!("could not read {tool}'s output: {first}"))
    }

    /// An audit run's output, or its status when the run gave none to read (06.106, 06.107): a usage error says
    /// the tool file does not fit the installed release (`unavailable`); a run that could not start, was killed or
    /// ran past its time is `skipped`.
    pub fn of_outcome(outcome: OpOutcome) -> Result<ToolOutput, AuditStatus> {
        match outcome {
            OpOutcome::Usage(u) => Err(AuditStatus::Unavailable(u.to_string())),
            other => other.output().map_err(|note| AuditStatus::Skipped(note.text)),
        }
    }
}

/// Whether a test should get the code. Its word is its key in `tests` (`match`, `no_match`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Expect {
    /// A `match` test: it should.
    Match,
    /// A `no_match` test: it should not.
    NoMatch,
    /// A `fails` test: the tool fails, and says why (06.73).
    Fails,
}

/// One test's run, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRun {
    /// The test's text (cut for display).
    pub text: String,
    /// Whether it should get the code.
    pub expect: Expect,
    /// What the report read.
    pub hits: Vec<Hit>,
}

/// Cut to 60 characters (06.111).
pub fn cut(text: &str) -> String {
    let one = text.replace('\n', "\\n");
    if one.chars().count() <= 60 { one } else { format!("{}...", forge_core::text::first(&one, 57)) }
}

/// What a rule expects of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected<'a> {
    /// The tool that runs.
    pub tool: &'a ToolId,
    /// The text naming the expected codes.
    pub text: &'a str,
    /// The codes, under the installed release's names.
    pub codes: &'a [String],
}

/// Judges the tests' runs against what the rule expects, after the effective-config reading (06.108, 06.111,
/// 06.112).
pub fn judge(expected: &Expected<'_>, effective: Option<AuditStatus>, runs: &[TestRun]) -> AuditStatus {
    let (expects, codes, tool) = (expected.text, expected.codes, expected.tool);
    if let Some(s @ AuditStatus::Unsatisfied(_)) = effective.clone() {
        return s;
    }
    let has_match = runs.iter().any(|r| r.expect == Expect::Match);
    if !has_match && effective.is_none() {
        return AuditStatus::Skipped("the rule has no match test and the tool file no effective config".to_owned());
    }
    let gets = |r: &TestRun, sev: Severity| {
        r.hits.iter().any(|h| h.severity == sev && h.code.as_ref().is_some_and(|c| codes.contains(c)))
    };
    for r in runs {
        match r.expect {
            Expect::Match if gets(r, Severity::Error) => {}
            Expect::Match if gets(r, Severity::Advice) => {
                return AuditStatus::Unsatisfied(format!(
                    "{expects} is only a warning in your {tool} config, and Forge's checks do not block on warnings (e.g. {})",
                    cut(&r.text)
                ));
            }
            Expect::Match => {
                return AuditStatus::Unsatisfied(format!("{expects} not reported for: {}", cut(&r.text)));
            }
            Expect::NoMatch if gets(r, Severity::Error) || gets(r, Severity::Advice) => {
                return AuditStatus::Unsatisfied(format!("{expects} reported for a no_match test: {}", cut(&r.text)));
            }
            Expect::NoMatch | Expect::Fails => {}
        }
    }
    AuditStatus::Satisfied
}

/// The codes on, read from an `effective.op` output with `effective.text`.
pub fn codes_in_text(text: &EffectiveText, output: &str) -> Vec<String> {
    let mut on = false;
    let mut out = Vec::new();
    for l in output.lines() {
        if !on {
            on = l.trim() == text.after.trim();
            continue;
        }
        if l.trim() == text.until.trim() {
            break;
        }
        let mut at = 0;
        while let Ok(Some(c)) = text.code.regex().captures_from_pos(l, at) {
            let Some(whole) = c.get(0) else { break };
            let code = c.name("code").unwrap_or(whole).as_str().to_owned();
            if !out.contains(&code) {
                out.push(code);
            }
            at = whole.end().max(at + 1);
        }
    }
    out
}

/// The `unsatisfied` text for a code not on (06.108).
pub fn not_on(code: &str, tool: &ToolId) -> AuditStatus {
    AuditStatus::Unsatisfied(format!(
        "{code} not on at a level that blocks in the config {tool} runs with here: the project's config switches it off, or does not include Forge's settings ({} apply says what to change)",
        forge_core::PROGRAM
    ))
}

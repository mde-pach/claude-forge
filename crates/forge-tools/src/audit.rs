//! Audits (06.104–06.113): whether the project's tool, as configured, reports what a rule expects. This module
//! types the `audit` section and judges a run's results into an [`AuditStatus`]; writing the tests into the
//! rule's scope and removing them is the caller's (forge-apply / forge-app), as it is a project write.

use forge_core::ids::ToolId;
use forge_core::output::Severity;
use forge_packs::model::tool_audit::CodePointer;
pub use forge_packs::model::tool_audit::{
    Applies, Audit, AuditReport, CodeAt, Effective, EffectiveText, Example, Sources,
};
use serde::Serialize;
use serde_json::Value;

use crate::config::says::{LayerSays, unstated_text};
use crate::ops::{OpOutcome, Refusal};
use crate::output::ToolOutput;
use crate::read::Hit;
use crate::resolve::Unavailable;

/// What the skip of an audit's report a hit matches says, if one does.
pub fn skip_for(report: &AuditReport, hit: &Hit) -> Option<String> {
    report.skip_for(&hit.fields)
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
        return AuditStatus::Skipped(
            "the rule has no match test, and no config says whether its codes are on".to_owned(),
        );
    }
    // a rule of settings alone names no code: any error its tool reports is the one expected
    let expects = if codes.is_empty() { "an error" } else { expects };
    let expected = |h: &Hit| codes.is_empty() || h.code.as_ref().is_some_and(|c| codes.contains(c));
    let gets = |r: &TestRun, sev: Severity| r.hits.iter().any(|h| h.severity == sev && expected(h));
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

/// The config a tool runs with, as the audit reads codes in it (06.108).
#[derive(Debug, Clone, PartialEq)]
pub enum RunsWith {
    /// The codes on, named in the text `effective.op` printed.
    Codes(Vec<String>),
    /// The settings `effective.op` printed.
    Printed(Value),
    /// The settings its config files state, read through the dialect: never the tool's own defaults.
    Stated(Value),
}

impl RunsWith {
    /// What `effective.op` printed; `None` when it holds no config.
    pub fn printed(eff: &Effective, out: &ToolOutput) -> Option<RunsWith> {
        match &eff.text {
            Some(text) => Some(RunsWith::Codes(codes_in_text(text, &out.both()))),
            None => crate::read::json::first_object(&out.stdout).map(RunsWith::Printed),
        }
    }

    /// Whether every one of `codes`, as the installed release names them, is on at a level that blocks; `None`: the
    /// config does not say it of one, and says of none that it is not.
    pub fn judge(&self, eff: &Effective, codes: &[String], tool: &ToolId) -> Option<AuditStatus> {
        if codes.is_empty() {
            return None;
        }
        if let RunsWith::Printed(settings) | RunsWith::Stated(settings) = self
            && eff.off.iter().any(|off| off.holds(settings))
        {
            return Some(not_on(&codes[0], tool));
        }
        let says = match self {
            RunsWith::Codes(_) => LayerSays::default(),
            RunsWith::Printed(settings) | RunsWith::Stated(settings) => {
                LayerSays::printed(|code| at_code(eff, settings, code).next())
            }
        };
        if let Some((lack, codes)) = says.unstated(|c| codes.iter().any(|k| k == c)).pop_first() {
            return Some(AuditStatus::Unsatisfied(unstated_text(tool.as_str(), lack, &codes)));
        }
        let on = |code: &String| {
            let names = std::iter::once(code.as_str()).chain(says.names(code));
            names.map(|name| self.has(eff, name)).max().flatten()
        };
        let on: Vec<Option<bool>> = codes.iter().map(on).collect();
        match on.iter().position(|on| *on == Some(false)) {
            Some(i) => Some(not_on(&codes[i], tool)),
            None => on.iter().all(Option::is_some).then_some(AuditStatus::Satisfied),
        }
    }

    /// Whether the code of this name is on; `None`: the config leaves it to the tool, or does not say.
    fn has(&self, eff: &Effective, code: &str) -> Option<bool> {
        let (settings, every) = match self {
            RunsWith::Codes(on) => return Some(on.iter().any(|c| c == code)),
            RunsWith::Printed(settings) => (settings, !eff.own.contains(&Value::Null)),
            RunsWith::Stated(settings) => (settings, false),
        };
        // a list of codes says what it adds, not what another key takes away
        let lists = |at: &CodeAt| at.pointers.iter().any(CodePointer::appends);
        if eff.at.iter().any(lists) {
            return None;
        }
        let level = at_code(eff, settings, code).find_map(|stated| match stated {
            Value::Array(items) => items.first(),
            Value::Object(_) | Value::Null => None,
            level => Some(level),
        });
        match level {
            Some(level) if eff.own.contains(level) => None,
            Some(level) => Some(eff.on.contains(level)),
            None => every.then_some(false),
        }
    }
}

/// What `settings` holds at each pointer of the first `at` entry `code` matches, in their order.
fn at_code<'v>(eff: &Effective, settings: &'v Value, code: &str) -> impl Iterator<Item = &'v Value> {
    let placed = eff.at.iter().find_map(|at| Some((at, at.code.fields(code)?)));
    let pointers = placed.map(|(at, parts)| at.pointers.iter().map(|p| p.of(code, &parts)).collect::<Vec<_>>());
    pointers.into_iter().flatten().filter_map(|p| p.get(settings))
}

/// The codes on, read from an `effective.op` output with `effective.text`.
fn codes_in_text(text: &EffectiveText, output: &str) -> Vec<String> {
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
        for c in text.code.captures_iter(l) {
            let code = c.name("code").or_else(|| c.get(0)).map_or("", |m| m.as_str()).to_owned();
            if !out.contains(&code) {
                out.push(code);
            }
        }
    }
    out
}

/// The `unsatisfied` text for a code not on (06.108).
fn not_on(code: &str, tool: &ToolId) -> AuditStatus {
    AuditStatus::Unsatisfied(format!(
        "{code} not on at a level that blocks in the config {tool} runs with here: the project's config switches it off, or does not include Forge's settings ({} apply says what to change)",
        forge_core::PROGRAM
    ))
}

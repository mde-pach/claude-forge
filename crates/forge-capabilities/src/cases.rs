//! Capability tests (05.62–05.64): each `tests.selected` and `tests.not_selected` prompt asked as a first prompt
//! with the capability as the only candidate. A case replays the answer recorded for its call in the capability's
//! [`Recording`] (`capabilities/<name>.answers.json`), keyed by the hash of the call; a missing or stale recording
//! fails the case. Only recording ([`Answers::Record`]) asks the configured selector (R0 164, 165).

use std::collections::BTreeMap;
use std::fmt;

use forge_core::hash::Sha256Hex;
use forge_core::ids::CapabilityId;
use forge_packs::model::items::Capability;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::SelectorConfig;
use crate::digest::{Digest, DigestLimits};
use crate::select::{Verdict, call_for, decide_one};
use crate::selector::{SelectorAnswer, SelectorCall, StatementKey};
use crate::session::SelectorHere;

/// The hash a recorded answer is kept under: the sha256 of the call (digest and statements) and of what in the
/// selector configuration shapes an answer (protocol, endpoint, model) (05.64).
pub fn request_hash(config: &SelectorConfig, call: &SelectorCall) -> Sha256Hex {
    let selector = json!({"protocol": config.protocol, "endpoint": config.endpoint, "model": config.model});
    let whole = json!({"selector": selector, "call": call});
    Sha256Hex::of_bytes(whole.to_string().as_bytes())
}

/// One recorded answer: the prompt it was asked for (for the reader) and the values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recorded {
    /// The test prompt.
    pub prompt: String,
    /// The values, by statement key.
    pub values: BTreeMap<StatementKey, f64>,
}

/// A capability's recorded selector answers, `capabilities/<name>.answers.json` beside its file: an object from
/// request hash to [`Recorded`] (05.64).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recording {
    answers: BTreeMap<String, Recorded>,
}

impl Recording {
    /// The recording in `bytes`; the message when they are not one.
    pub fn parse(bytes: &[u8]) -> Result<Recording, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    /// The file's bytes: pretty JSON, keys sorted, ending in a newline.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec_pretty(self).unwrap_or_default();
        out.push(b'\n');
        out
    }

    /// The answer recorded for `hash`.
    pub fn get(&self, hash: &Sha256Hex) -> Option<SelectorAnswer> {
        self.answers.get(hash.as_str()).map(|r| SelectorAnswer { values: r.values.clone() })
    }

    fn put(&mut self, hash: &Sha256Hex, prompt: &str, answer: &SelectorAnswer) {
        self.answers
            .insert(hash.as_str().to_owned(), Recorded { prompt: prompt.to_owned(), values: answer.values.clone() });
    }

    /// Whether it holds no answer.
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }
}

/// Where a capability's cases get their answers.
#[derive(Debug, Clone, Copy)]
pub enum Answers<'a> {
    /// Replayed from the capability's recording: `None` when it has none, `Err` when it does not parse.
    Replay(Option<Result<&'a Recording, &'a str>>),
    /// Asked of the selector, each answer recorded (`forge pack test --record`).
    Record(SelectorHere<'a>),
}

/// Which list a test case is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseKind {
    /// `tests.selected`: must select.
    Selected,
    /// `tests.not_selected`: must not.
    NotSelected,
}

impl CaseKind {
    /// As written in the file and in a failure.
    pub fn as_str(self) -> &'static str {
        match self {
            CaseKind::Selected => "selected",
            CaseKind::NotSelected => "not_selected",
        }
    }

    fn wants(self) -> Verdict {
        match self {
            CaseKind::Selected => Verdict::Selected,
            CaseKind::NotSelected => Verdict::NotSelected,
        }
    }
}

/// Whether the answer was replayed or asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    /// A real selector call, recorded.
    Called,
    /// From the recording.
    Replayed,
}

/// How one case ended.
#[derive(Debug, Clone, PartialEq)]
pub enum CaseOutcome {
    /// The verdict is the one wanted.
    Pass {
        /// Where the answer came from.
        answered: Answered,
    },
    /// The other verdict (05.62).
    Fail {
        /// The values, as `0.912,-`.
        values: String,
        /// The threshold.
        threshold: f64,
    },
    /// No answer (05.63): none recorded for the call, or, when recording, the selector could not answer. Never
    /// skipped.
    NotAnswered(String),
}

/// One case's result.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseResult {
    /// The capability.
    pub capability: CapabilityId,
    /// Its list.
    pub kind: CaseKind,
    /// The prompt.
    pub prompt: String,
    /// How it ended.
    pub outcome: CaseOutcome,
}

impl CaseResult {
    /// Whether it passed.
    pub fn passed(&self) -> bool {
        matches!(self.outcome, CaseOutcome::Pass { .. })
    }
}

impl fmt::Display for CaseResult {
    /// `PASS …`, or the failure line of 05.62 / 05.63.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.outcome {
            CaseOutcome::Pass { .. } => write!(f, "PASS {} {} {:?}", self.capability, self.kind.as_str(), self.prompt),
            CaseOutcome::Fail { values, threshold } => write!(
                f,
                "FAIL {} {} {:?}: values {values}, threshold {threshold}",
                self.capability,
                self.kind.as_str(),
                self.prompt
            ),
            CaseOutcome::NotAnswered(why) => {
                write!(f, "FAIL {} {:?}: {why}", self.capability, self.prompt)
            }
        }
    }
}

/// The results of a capability's cases and, when recording, the recording made.
#[derive(Debug, Default)]
pub struct CaseRun {
    /// One per case, selected ones first, each list in file order.
    pub results: Vec<CaseResult>,
    /// The answers asked for, one per case the selector answered (recording only).
    pub recorded: Option<Recording>,
}

/// What a case without a recorded answer says (R0 165).
pub fn record_again(capability: &CapabilityId) -> String {
    format!("record again: forge pack test --record {capability}")
}

/// Runs `capability`'s test cases with `answers`.
pub fn run_cases(
    capability: &Capability,
    answers: Answers<'_>,
    config: &SelectorConfig,
    limits: &DigestLimits,
) -> CaseRun {
    let mut run = CaseRun::default();
    let mut recording = Recording::default();
    let cases = capability
        .selected
        .iter()
        .map(|p| (CaseKind::Selected, p))
        .chain(capability.not_selected.iter().map(|p| (CaseKind::NotSelected, p)));
    for (kind, prompt) in cases {
        let call = call_for(Digest::first_prompt(prompt, limits), &[capability]);
        let hash = request_hash(config, &call);
        let answer = match answers {
            Answers::Replay(None) => Err(record_again(&capability.id)),
            Answers::Replay(Some(Err(why))) => Err(format!("{why}; {}", record_again(&capability.id))),
            Answers::Replay(Some(Ok(r))) => {
                r.get(&hash).map(|a| (a, Answered::Replayed)).ok_or_else(|| record_again(&capability.id))
            }
            Answers::Record(SelectorHere::Off(why)) => Err(why.to_string()),
            Answers::Record(SelectorHere::On(s)) => match s.answer(&call) {
                Ok(a) => {
                    recording.put(&hash, prompt, &a);
                    Ok((a, Answered::Called))
                }
                Err(e) => Err(e.to_string()),
            },
        };
        let outcome = match answer {
            Err(why) => CaseOutcome::NotAnswered(why),
            Ok((answer, answered)) => {
                let d = decide_one(capability, &answer);
                if d.verdict == kind.wants() {
                    CaseOutcome::Pass { answered }
                } else {
                    CaseOutcome::Fail { values: d.values_text(), threshold: d.threshold }
                }
            }
        };
        run.results.push(CaseResult { capability: capability.id.clone(), kind, prompt: prompt.clone(), outcome });
    }
    if matches!(answers, Answers::Record(_)) {
        run.recorded = Some(recording);
    }
    run
}

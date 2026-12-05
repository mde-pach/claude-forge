//! Capability tests (05.62–05.64): each `tests.selected` and `tests.not_selected` prompt asked of the configured
//! selector for real, as a first prompt with the capability as the only candidate. Answers are kept in the
//! answer cache, keyed by the hash of the whole call; any changed input makes a real call.

use std::fmt;
use std::path::PathBuf;

use forge_core::fs::{Mode, write_atomic_mode};
use forge_core::hash::Sha256Hex;
use forge_core::ids::{CapabilityId, PathComponent};
use forge_core::world::home::Home;
use forge_packs::model::items::Capability;
use serde_json::json;

use crate::config::SelectorConfig;
use crate::digest::{Digest, DigestLimits};
use crate::error::StoreError;
use crate::select::{Verdict, call_for, decide_one};
use crate::selector::{SelectorAnswer, SelectorCall};
use crate::session::SelectorHere;

/// A kept answer's mode (spec 12).
const FILE_MODE: u32 = 0o600;

/// The hash a selector answer is kept under: the sha256 of the call (digest and statements) and the selector
/// configuration (05.64).
pub fn request_hash(config: &SelectorConfig, call: &SelectorCall) -> Sha256Hex {
    let whole = json!({"configuration": config.as_value(), "call": call});
    Sha256Hex::of_bytes(whole.to_string().as_bytes())
}

/// The selector answers kept for `forge pack test`, `<cache>/selector/<request hash>.json`. A value with an
/// owner, not a global (R0 23).
#[derive(Debug, Clone)]
pub struct AnswerCache<'h> {
    home: &'h Home,
}

impl<'h> AnswerCache<'h> {
    /// The cache under `home`'s cache root.
    pub fn new(home: &'h Home) -> AnswerCache<'h> {
        AnswerCache { home }
    }

    fn path(&self, hash: &Sha256Hex) -> Option<PathBuf> {
        PathComponent::parse(hash.as_str()).ok().map(|c| self.home.selector_answer(&c))
    }

    /// The answer kept for `hash`; `None` when none is (or the file does not parse: it is asked again).
    pub fn get(&self, hash: &Sha256Hex) -> Option<SelectorAnswer> {
        let bytes = std::fs::read(self.path(hash)?).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Keeps `answer` for `hash`.
    pub fn put(&self, hash: &Sha256Hex, answer: &SelectorAnswer) -> Result<(), StoreError> {
        let Some(path) = self.path(hash) else { return Ok(()) };
        let bytes = serde_json::to_vec(answer).unwrap_or_default();
        write_atomic_mode(&path, &bytes, Mode::Set(FILE_MODE)).map_err(|e| StoreError::Write { path: e.path, source: e.source })
    }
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

/// Whether the call was made or the answer kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    /// A real selector call.
    Called,
    /// From the answer cache.
    Kept,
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
    /// The selector could not answer (05.63): no consent or key here, or a failure. Never skipped.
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
            CaseOutcome::NotAnswered(why) => write!(f, "FAIL {} {:?}: {why}", self.capability, self.prompt),
        }
    }
}

/// The results of a capability's cases, and what could not be kept in the answer cache.
#[derive(Debug, Default)]
pub struct CaseRun {
    /// One per case, selected ones first, each list in file order.
    pub results: Vec<CaseResult>,
    /// Answers that could not be kept (the next run asks again).
    pub not_kept: Vec<StoreError>,
}

/// Runs `capability`'s test cases against `selector`, through `cache`.
pub fn run_cases(
    capability: &Capability,
    selector: SelectorHere<'_>,
    config: &SelectorConfig,
    cache: &AnswerCache<'_>,
    limits: &DigestLimits,
) -> CaseRun {
    let mut run = CaseRun::default();
    let cases = capability
        .selected
        .iter()
        .map(|p| (CaseKind::Selected, p))
        .chain(capability.not_selected.iter().map(|p| (CaseKind::NotSelected, p)));
    for (kind, prompt) in cases {
        let call = call_for(Digest::first_prompt(prompt, limits), &[capability]);
        let outcome = match selector {
            SelectorHere::Off(why) => CaseOutcome::NotAnswered(why.to_string()),
            SelectorHere::On(s) => {
                let hash = request_hash(config, &call);
                let answer = match cache.get(&hash) {
                    Some(a) => Ok((a, Answered::Kept)),
                    None => s.answer(&call).map(|a| {
                        if let Err(e) = cache.put(&hash, &a) {
                            run.not_kept.push(e);
                        }
                        (a, Answered::Called)
                    }),
                };
                match answer {
                    Err(e) => CaseOutcome::NotAnswered(e.to_string()),
                    Ok((answer, answered)) => {
                        let d = decide_one(capability, &answer);
                        if d.verdict == kind.wants() {
                            CaseOutcome::Pass { answered }
                        } else {
                            CaseOutcome::Fail { values: d.values_text(), threshold: d.threshold }
                        }
                    }
                }
            }
        };
        run.results.push(CaseResult { capability: capability.id.clone(), kind, prompt: prompt.clone(), outcome });
    }
    run
}

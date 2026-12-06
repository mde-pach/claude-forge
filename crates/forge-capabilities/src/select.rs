//! The relevant gate (05.19, 05.20, 05.35): one selector call for every statement of every candidate, then one
//! decision per candidate from the values and its threshold.

use forge_core::ids::CapabilityId;
use forge_packs::model::items::Capability;

use crate::digest::Digest;
use crate::selector::{SelectorAnswer, SelectorCall, Statement, StatementKey};

/// The threshold of a capability whose file sets none (05 "Threshold").
pub const DEFAULT_THRESHOLD: f64 = 0.7;

/// A capability's threshold.
pub fn threshold(capability: &Capability) -> f64 {
    capability.threshold.unwrap_or(DEFAULT_THRESHOLD)
}

/// The call asking about `candidates` for `digest`: their statements in candidate order, then `relevant` order.
pub fn call_for(digest: Digest, candidates: &[&Capability]) -> SelectorCall {
    let statements = candidates
        .iter()
        .flat_map(|c| {
            c.relevant
                .iter()
                .enumerate()
                .map(|(i, text)| Statement { key: StatementKey::of(&c.id, i), text: text.clone() })
        })
        .collect();
    SelectorCall { digest, statements }
}

/// Whether the selector selected a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// One statement's value is at or above the threshold.
    Selected,
    /// None is.
    NotSelected,
}

impl Verdict {
    /// As the capability log writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Selected => "selected",
            Verdict::NotSelected => "not-selected",
        }
    }
}

/// The selector's decision on one capability.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    /// The capability.
    pub id: CapabilityId,
    /// One value per statement, in order; `None` for one the answer left out or gave outside 0 to 1 (05.20).
    pub values: Vec<Option<f64>>,
    /// The threshold applied.
    pub threshold: f64,
    /// The verdict.
    pub verdict: Verdict,
}

impl Decision {
    /// The values as the log and test failures write them: `0.912`, `-` for none.
    pub fn values_text(&self) -> String {
        self.values
            .iter()
            .map(|v| v.map_or_else(|| "-".to_owned(), |v| format!("{v:.3}")))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// One decision per candidate, in candidate order (05.19, 05.20).
pub fn decide(candidates: &[&Capability], answer: &SelectorAnswer) -> Vec<Decision> {
    candidates.iter().map(|c| decide_one(c, answer)).collect()
}

/// The decision on one capability: selected when a statement's value, between 0 and 1, reaches its threshold.
pub fn decide_one(capability: &Capability, answer: &SelectorAnswer) -> Decision {
    let values: Vec<Option<f64>> = (0..capability.relevant.len())
        .map(|i| answer.values.get(&StatementKey::of(&capability.id, i)).copied().filter(|v| (0.0..=1.0).contains(v)))
        .collect();
    let threshold = threshold(capability);
    let verdict =
        if values.iter().flatten().any(|v| *v >= threshold) { Verdict::Selected } else { Verdict::NotSelected };
    Decision { id: capability.id.clone(), values, threshold, verdict }
}

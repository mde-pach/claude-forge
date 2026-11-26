//! Duplicate capabilities (§20.8): two capabilities for the same purpose with the same means (the
//! same tool and essentially the same steps), so that an agent would do the same thing whichever it
//! followed. Two for one purpose with different tools are not duplicates: they are choices (a
//! browser driven with Playwright or with Puppeteer). `forge test` asks the capability engine
//! about every pair, two questions each, and a pair at or above the threshold on both is one.
//!
//! The framing, the two questions and the batching were chosen on labelled pairs (rewordings of
//! shipped capabilities; pairs with another tool, another purpose or a neighbouring one), then
//! checked on held-out pairs and on every pair of the built-in capabilities, twice.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use forge_core::examples::{ExampleKind, ExampleResult, ExampleVerdict};
use forge_core::{Note, NoteKind};
use forge_packs::model::{Capability, DEFAULT_THRESHOLD};
use serde_json::{Map, Value, json};

use crate::engine::EngineError;
use crate::jev::Jev;

/// The target kind of the results.
pub const TARGET: &str = "capability-duplicates";
/// The other capabilities asked about per request.
pub const BATCH: usize = 10;
/// A pair is a duplicate when both values reach it.
pub const THRESHOLD: f64 = DEFAULT_THRESHOLD;

pub const SITUATION: &str = "A tool gives a coding agent procedures, called capabilities, for some tasks. `capability` is one of them: what it is for (`description`) and the steps the agent follows (`procedure`).";
pub const TASK: &str = "Compare `capability` with `other_capability`.";
pub const PURPOSE: &str = "`capability` and `other_capability` are for the same purpose: the same kind of task, to find out or do the same thing.";
pub const PURPOSE_TRUE: &str = "The same purpose, whatever tool each uses.";
pub const PURPOSE_FALSE: &str = "Different purposes; at most related or one a step of the other.";
pub const MEANS: &str = "`capability` and `other_capability` use the same means: the same tool and essentially the same steps.";
pub const MEANS_TRUE: &str =
    "The same tool and steps, even if worded differently or for projects in different languages.";
pub const MEANS_FALSE: &str = "A different tool, engine or method.";

/// Asks the engine: Jev, or a fake in the tests.
pub trait Judge: Sync {
    fn ask(
        &self,
        state: &Value,
        questions: &Map<String, Value>,
    ) -> Result<BTreeMap<String, f64>, EngineError>;
}

impl Judge for Jev {
    fn ask(
        &self,
        state: &Value,
        questions: &Map<String, Value>,
    ) -> Result<BTreeMap<String, f64>, EngineError> {
        Jev::ask(self, state, questions)
    }
}

fn shown(c: &Capability) -> Value {
    json!({"name": c.id, "description": c.description, "procedure": c.text})
}

/// One request: `cap` as the state, the purpose and means questions for each of `others`.
pub fn request(cap: &Capability, others: &[&Capability]) -> (Value, Map<String, Value>) {
    let state = json!({"situation": SITUATION, "capability": shown(cap)});
    let mut qs = Map::new();
    for (n, o) in others.iter().enumerate() {
        let other = shown(o);
        for (what, statement, t, f) in [
            ("purpose", PURPOSE, PURPOSE_TRUE, PURPOSE_FALSE),
            ("means", MEANS, MEANS_TRUE, MEANS_FALSE),
        ] {
            qs.insert(
                format!("{n}#{what}"),
                json!({"type": "noul",
                    "instructions": {"task": TASK, "other_capability": other, "statement": statement},
                    "criteria": {"true": t, "false": f}}),
            );
        }
    }
    (state, qs)
}

/// A pair the engine judged, with its two values.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub a: String,
    pub b: String,
    pub purpose: f64,
    pub means: f64,
}

impl Pair {
    pub fn duplicate(&self) -> bool {
        self.purpose >= THRESHOLD && self.means >= THRESHOLD
    }
}

/// The result of each of `tested`: compared with every other capability of `tested` and of
/// `others` (a capability with the same id, a local one replacing a built-in, is the same one),
/// each pair once, `threads` requests at a time. A capability fails naming its duplicates; all
/// are skipped when the engine cannot answer.
pub fn check(
    tested: &[&Capability],
    others: &[&Capability],
    judge: &dyn Judge,
    threads: usize,
) -> Vec<ExampleResult> {
    let mut all: Vec<&Capability> = tested.to_vec();
    all.extend(
        others
            .iter()
            .copied()
            .filter(|o| !tested.iter().any(|t| t.id == o.id)),
    );
    // each tested capability against the ones after it: every pair once
    let mut jobs: Vec<(usize, Vec<&Capability>)> = Vec::new();
    for i in 0..tested.len() {
        let rest: Vec<&Capability> = all[i + 1..].to_vec();
        for group in rest.chunks(BATCH) {
            jobs.push((i, group.to_vec()));
        }
    }
    let next = AtomicUsize::new(0);
    let answers: Vec<Result<Vec<Pair>, EngineError>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads.max(1))
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some((i, group)) = jobs.get(k) else { break };
                        let cap = tested[*i];
                        let (state, qs) = request(cap, group);
                        out.push(judge.ask(&state, &qs).map(|v| {
                            group
                                .iter()
                                .enumerate()
                                .map(|(n, o)| Pair {
                                    a: cap.id.clone(),
                                    b: o.id.clone(),
                                    purpose: v.get(&format!("{n}#purpose")).copied().unwrap_or(0.0),
                                    means: v.get(&format!("{n}#means")).copied().unwrap_or(0.0),
                                })
                                .collect()
                        }));
                    }
                    out
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    let mut pairs = Vec::new();
    for a in answers {
        match a {
            Ok(p) => pairs.extend(p),
            Err(e) => return tested.iter().map(|c| result(c, skip(&e))).collect(),
        }
    }
    tested
        .iter()
        .map(|c| {
            let mut dups: Vec<String> = pairs
                .iter()
                .filter(|p| p.duplicate() && (p.a == c.id || p.b == c.id))
                .map(|p| {
                    let other = if p.a == c.id { &p.b } else { &p.a };
                    format!("{other} (purpose {:.2}, means {:.2})", p.purpose, p.means)
                })
                .collect();
            dups.sort();
            let verdict = if dups.is_empty() {
                ExampleVerdict::Pass
            } else {
                ExampleVerdict::Fail {
                    why: format!(
                        "the same purpose and means as {}: merge them into one capability",
                        dups.join(", ")
                    ),
                }
            };
            result(c, verdict)
        })
        .collect()
}

fn result(c: &Capability, verdict: ExampleVerdict) -> ExampleResult {
    ExampleResult::new(&c.id, TARGET, ExampleKind::NoMatch, 1, verdict)
}

fn skip(e: &EngineError) -> ExampleVerdict {
    ExampleVerdict::Skip {
        note: Note::new(
            NoteKind::Environment,
            match e {
                EngineError::Off => {
                    "the capability engine is off on this machine (forge apply --user sets it up)"
                        .to_string()
                }
                EngineError::Unauthorized => "the capability engine refused its key (401)".into(),
                EngineError::Environment(w) | EngineError::Failure(w) => w.clone(),
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn cap(id: &str, text: &str) -> Capability {
        serde_json::from_value(json!({
            "id": id, "description": format!("{id} d"), "relevant": ["The task is one."],
            "deliver": "on-demand", "text": text,
        }))
        .unwrap()
    }

    /// Both values high for a pair whose procedures are the same text, purpose only for "alt".
    struct Fake(Mutex<Vec<usize>>);
    impl Judge for Fake {
        fn ask(
            &self,
            state: &Value,
            qs: &Map<String, Value>,
        ) -> Result<BTreeMap<String, f64>, EngineError> {
            self.0.lock().unwrap().push(qs.len() / 2);
            let mine = state["capability"]["procedure"].as_str().unwrap();
            Ok(qs
                .iter()
                .map(|(k, q)| {
                    let other = q["instructions"]["other_capability"]["procedure"]
                        .as_str()
                        .unwrap();
                    let same = other == mine;
                    let v = if k.ends_with("#purpose") {
                        if same || other == "alt" { 0.9 } else { 0.1 }
                    } else if same {
                        0.9
                    } else {
                        0.1
                    };
                    (k.clone(), v)
                })
                .collect())
        }
    }

    struct Down;
    impl Judge for Down {
        fn ask(
            &self,
            _: &Value,
            _: &Map<String, Value>,
        ) -> Result<BTreeMap<String, f64>, EngineError> {
            Err(EngineError::Off)
        }
    }

    // A pair with the same purpose and means fails on each side, naming the other; the same purpose
    // with other means passes; a local capability replacing a built-in one (same id) is not
    // compared with it; every pair is asked once, in batches; an engine that cannot answer skips.
    #[test]
    fn duplicates_by_purpose_and_means() {
        let a = cap("x/a", "run the inspector");
        let b = cap("y/b", "run the inspector");
        let alt = cap("z/alt", "alt");
        let a_builtin = cap("x/a", "run the inspector");
        let quiet: Vec<Capability> = (0..BATCH)
            .map(|i| cap(&format!("q/n{i}"), &format!("q{i}")))
            .collect();
        let mut others: Vec<&Capability> = vec![&alt, &a_builtin];
        others.extend(quiet.iter());
        let fake = Fake(Mutex::new(Vec::new()));
        let r = check(&[&a, &b], &others, &fake, 3);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].label(), "x/a capability-duplicates no_match example 1");
        assert!(
            matches!(&r[0].verdict, ExampleVerdict::Fail { why } if why == "the same purpose and means as y/b (purpose 0.90, means 0.90): merge them into one capability"),
            "{:?}",
            r[0].verdict
        );
        assert!(matches!(&r[1].verdict, ExampleVerdict::Fail { why } if why.contains("as x/a (")));
        // x/a against b, alt and the 10 quiet (12: 10 + 2); y/b against alt and the quiet (11: 10 + 1)
        let mut asked = fake.0.lock().unwrap().clone();
        asked.sort();
        assert_eq!(asked, [1, 2, 10, 10], "{asked:?}");
        let r = check(&[&a, &alt], &quiet.iter().collect::<Vec<_>>(), &fake, 1);
        assert!(r.iter().all(|r| r.verdict == ExampleVerdict::Pass), "{r:?}");
        let r = check(&[&a], &others, &Down, 2);
        assert!(matches!(r[0].verdict, ExampleVerdict::Skip { .. }));
    }

    // The request names each part and asks two questions per other capability, keyed by its place.
    #[test]
    fn the_request() {
        let a = cap("x/a", "t");
        let b = cap("y/b", "u");
        let (state, qs) = request(&a, &[&b]);
        assert_eq!(state["situation"], SITUATION);
        assert_eq!(state["capability"]["name"], "x/a");
        assert_eq!(state["capability"]["procedure"], "t");
        assert_eq!(qs.keys().collect::<Vec<_>>(), ["0#purpose", "0#means"]);
        assert_eq!(
            qs["0#purpose"]["instructions"]["other_capability"]["description"],
            "y/b d"
        );
        assert_eq!(qs["0#means"]["criteria"]["false"], MEANS_FALSE);
    }
}

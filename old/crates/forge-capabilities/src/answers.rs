//! The engine's answers already given, for `forge test` (§20.8): each question's value by what was
//! asked, so an example or a pair of capabilities that has not changed is not asked again. The key
//! is a hash of the model, the state and the question (its statement, instructions and criteria,
//! so a new framing asks again); the file holds the keys and values only, never a text, mode 0600.
//! A failed request stores nothing. Never used on a prompt: a session asks fresh.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

pub struct Answers {
    path: PathBuf,
    /// Read from the file unless asked fresh.
    known: Mutex<BTreeMap<String, f64>>,
    /// Asked in this run.
    new: Mutex<BTreeMap<String, f64>>,
    /// Answered from the file in this run.
    reused: std::sync::atomic::AtomicUsize,
}

impl Answers {
    /// The answers stored at `path`; none when `fresh` (they are still stored after).
    pub fn open(path: &Path, fresh: bool) -> Answers {
        let known = if fresh {
            BTreeMap::new()
        } else {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default()
        };
        Answers {
            path: path.to_path_buf(),
            known: Mutex::new(known),
            new: Mutex::new(BTreeMap::new()),
            reused: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// The key of `question` asked of `model` about `state`.
    pub fn key(model: &str, state: &Value, question: &Value) -> String {
        let mut h = Sha256::new();
        for part in [model.to_string(), state.to_string(), question.to_string()] {
            h.update(part.as_bytes());
            h.update([0]);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The questions of `qs` already answered, by their request key, and the ones left to ask.
    pub fn split(
        &self,
        model: &str,
        state: &Value,
        qs: &Map<String, Value>,
    ) -> (BTreeMap<String, f64>, Map<String, Value>) {
        let known = self.known.lock().map(|k| k.clone()).unwrap_or_default();
        let mut have = BTreeMap::new();
        let mut ask = Map::new();
        for (k, q) in qs {
            match known.get(&Answers::key(model, state, q)) {
                Some(v) => {
                    have.insert(k.clone(), *v);
                }
                None => {
                    ask.insert(k.clone(), q.clone());
                }
            }
        }
        self.reused
            .fetch_add(have.len(), std::sync::atomic::Ordering::Relaxed);
        (have, ask)
    }

    /// Records the answers to `asked` (by request key): only the questions answered.
    pub fn record(
        &self,
        model: &str,
        state: &Value,
        asked: &Map<String, Value>,
        values: &BTreeMap<String, f64>,
    ) {
        let entries: Vec<(String, f64)> = asked
            .iter()
            .filter_map(|(k, q)| values.get(k).map(|v| (Answers::key(model, state, q), *v)))
            .collect();
        if let (Ok(mut known), Ok(mut new)) = (self.known.lock(), self.new.lock()) {
            for (k, v) in entries {
                known.insert(k.clone(), v);
                new.insert(k, v);
            }
        }
    }

    /// How many answers this run asked for.
    pub fn asked(&self) -> usize {
        self.new.lock().map(|n| n.len()).unwrap_or(0)
    }

    /// How many questions this run answered from earlier runs.
    pub fn reused(&self) -> usize {
        self.reused.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Writes the file: what it held and this run's answers. Best effort: a file that cannot be
    /// written means asking again next time.
    pub fn save(&self) {
        let mut all: BTreeMap<String, f64> = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if let Ok(new) = self.new.lock() {
            if new.is_empty() {
                return;
            }
            all.extend(new.iter().map(|(k, v)| (k.clone(), *v)));
        }
        let Some(dir) = self.path.parent() else {
            return;
        };
        if !crate::private_dir(dir) {
            return;
        }
        let tmp = self
            .path
            .with_extension(format!("tmp{}", std::process::id()));
        let Ok(mut f) = crate::private_file(&tmp, false) else {
            return;
        };
        use std::io::Write;
        if f.write_all(serde_json::to_string(&all).unwrap_or_default().as_bytes())
            .is_ok()
        {
            let _ = std::fs::rename(&tmp, &self.path);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // An answered question is answered again from the file in a later run, by what was asked
    // (another state, question or model is another key); --fresh reads nothing but still
    // stores; the file is the user's alone.
    #[test]
    fn answers_by_what_was_asked() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("engine/answers.json");
        let state = json!({"s": 1});
        let qs: Map<String, Value> = [
            ("a".to_string(), json!({"q": "a"})),
            ("b".to_string(), json!({"q": "b"})),
        ]
        .into_iter()
        .collect();
        let first = Answers::open(&path, false);
        let (have, ask) = first.split("m1", &state, &qs);
        assert!(have.is_empty());
        assert_eq!(ask.len(), 2);
        // b had no answer: only a is recorded
        first.record(
            "m1",
            &state,
            &ask,
            &[("a".to_string(), 0.8)].into_iter().collect(),
        );
        first.save();
        assert_eq!(first.asked(), 1);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!std::fs::read_to_string(&path).unwrap().contains("\"q\""));

        let second = Answers::open(&path, false);
        let (have, ask) = second.split("m1", &state, &qs);
        assert_eq!(have, [("a".to_string(), 0.8)].into_iter().collect());
        assert_eq!(ask.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(second.reused(), 1);
        assert_eq!(second.split("m2", &state, &qs).0.len(), 0);
        assert_eq!(second.split("m1", &json!({"s": 2}), &qs).0.len(), 0);

        let fresh = Answers::open(&path, true);
        assert!(fresh.split("m1", &state, &qs).0.is_empty());
    }
}

//! A rule's `when.facts` (§6.1), judged when the rule runs, on this machine: a fact may read
//! the environment and files git ignores (`db.url` reads `DATABASE_URL` and `.env`), so the
//! gate never changes the plan, the lock or the rules files. Only the facts a gate names are
//! computed, each once per place and run, from the repository's ecosystem data (§5.4).

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use forge_detect::signals::DirCtx;
use forge_packs::ecosystem::Data;
use forge_packs::model::Rule;

/// What leaves a rule out here: the first place's fact whose value is not one of `want`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmet {
    pub fact: String,
    pub value: String,
    pub want: Vec<String>,
}

/// The facts of one repository, as its rules' gates ask for them.
pub struct Facts {
    root: PathBuf,
    data: OnceLock<Option<Cow<'static, Data>>>,
    /// (place, fact) -> value.
    values: Mutex<HashMap<(String, String), String>>,
    /// rule id -> its gate.
    gates: Mutex<HashMap<String, Option<Unmet>>>,
}

impl Facts {
    pub fn new(root: &Path) -> Facts {
        Facts {
            root: root.to_path_buf(),
            data: OnceLock::new(),
            values: Mutex::new(HashMap::new()),
            gates: Mutex::new(HashMap::new()),
        }
    }

    fn data(&self) -> Option<&Data> {
        self.data
            .get_or_init(|| forge_packs::ecosystem::of(&self.root).ok())
            .as_deref()
    }

    /// The value of `fact` in the place `dir` ("" for the root); None when no ecosystem data
    /// declares it.
    pub fn value(&self, dir: &str, fact: &str) -> Option<String> {
        let key = (dir.to_string(), fact.to_string());
        let mut values = self.values.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = values.get(&key) {
            return Some(v.clone());
        }
        let data = self.data()?;
        let abs = if dir.is_empty() {
            self.root.clone()
        } else {
            self.root.join(dir)
        };
        let v = DirCtx::listing(data, &abs, &self.root).fact(fact)?;
        values.insert(key, v.clone());
        Some(v)
    }

    /// Whether the rule's `when.facts` leave it out here: None when it has none, or when in
    /// one of its places (`dirs`; None: the root) every fact has one of its values.
    pub fn unmet(&self, rule: &Rule, dirs: Option<&[String]>) -> Option<Unmet> {
        let facts = &rule.when.as_ref()?.facts;
        if facts.is_empty() {
            return None;
        }
        if let Some(g) = self
            .gates
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&rule.id)
        {
            return g.clone();
        }
        let root = [String::new()];
        let places = match dirs {
            Some(d) if !d.is_empty() => d,
            _ => &root[..],
        };
        let mut first = None;
        for dir in places {
            let miss = facts.iter().find_map(|(name, want)| {
                let value = self.value(dir, name).unwrap_or_default();
                (!want.as_slice().contains(&value)).then(|| Unmet {
                    fact: name.clone(),
                    value,
                    want: want.as_slice().to_vec(),
                })
            });
            match miss {
                None => {
                    first = None;
                    break;
                }
                Some(m) => {
                    first.get_or_insert(m);
                }
            }
        }
        self.gates
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(rule.id.clone(), first.clone());
        first
    }
}

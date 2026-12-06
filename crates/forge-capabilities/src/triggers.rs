//! Capability triggers (05.21–05.28, Formats "triggers.yaml"): the hook events at which Forge asks the capability
//! selector, read from their input. Forge's own data, embedded and parsed once; a trigger either **requests** (its
//! request text is what the task is now) or **keeps** text a later trigger reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::digest::is_claude_code_message;
use crate::error::{ConfigError, Origin};

/// The embedded triggers.
const TRIGGERS: &str = include_str!("../data/triggers.yaml");
/// Their name in messages.
const TRIGGERS_NAME: &str = "triggers.yaml";
/// What joins the parts of a request or a kept text.
const PART_SEPARATOR: &str = "\n\n";

/// A trigger's id (`prompt`, `task-started`, …).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TriggerId(String);

impl TriggerId {
    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TriggerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A dot path into a hook's input (`tool_input.status`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct DotPath(Vec<String>);

impl TryFrom<String> for DotPath {
    type Error = String;

    fn try_from(s: String) -> Result<DotPath, String> {
        let parts: Vec<String> = s.split('.').map(str::to_owned).collect();
        if parts.iter().any(String::is_empty) {
            return Err(format!("`{s}` is not a dot path"));
        }
        Ok(DotPath(parts))
    }
}

impl DotPath {
    fn get<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        self.0.iter().try_fold(v, |v, k| v.get(k))
    }

    /// The text at the path: a non-blank string, or a number.
    fn text(&self, v: &Value) -> Option<String> {
        match self.get(v)? {
            Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
}

/// One part of a request alternative.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Part {
    /// The text at a path of the input.
    Path(DotPath),
    /// The text a keeping trigger kept under the value at `key`.
    Kept { kept: TriggerId, key: DotPath },
}

/// What a keeping trigger keeps: the text at `text` under the value at `key`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Keep {
    key: DotPath,
    text: Vec<DotPath>,
}

/// One capability trigger: it requests (with the first alternative that gives text) or keeps, never both.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    /// Its id.
    pub id: TriggerId,
    /// The hook event it reads.
    pub event: String,
    /// The tools whose calls it reads (the hook entry's matcher); empty for events without a tool.
    #[serde(default)]
    pub tools: Vec<String>,
    each: Option<DotPath>,
    #[serde(default, rename = "match")]
    matches: BTreeMap<DotPath, String>,
    #[serde(default)]
    unless: BTreeMap<DotPath, String>,
    request: Option<Vec<Vec<Part>>>,
    keep: Option<Keep>,
    once: Option<DotPath>,
}

/// One hook entry the triggers need (spec 09's `trigger` entries): an event and the tools of its matcher.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TriggerEntry {
    /// The hook event.
    pub event: String,
    /// The matcher's tools; empty: no matcher.
    pub tools: Vec<String>,
}

/// A hook call, as the triggers read it.
#[derive(Debug, Clone, Copy)]
pub struct HookCall<'a> {
    /// The hook event's name.
    pub event: &'a str,
    /// The tool, for tool events.
    pub tool: Option<&'a str>,
    /// The hook's whole input.
    pub input: &'a Value,
}

/// A request a trigger made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The trigger.
    pub trigger: TriggerId,
    /// What the task is now.
    pub text: String,
}

/// What the triggers remember in a session: kept texts and `once` values (spec 09 "told").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerMemory {
    /// Per keeping trigger, the texts by key.
    kept: BTreeMap<TriggerId, BTreeMap<String, String>>,
    /// Per trigger, the `once` values it fired for.
    once: BTreeMap<TriggerId, BTreeSet<String>>,
}

/// What a hook call fired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fired {
    /// The requests made, in trigger order.
    pub requests: Vec<Request>,
    /// The memory after the call; equal to the one given when nothing was kept or marked.
    pub memory: TriggerMemory,
}

/// The file's shape.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggersFile {
    triggers: Vec<Trigger>,
}

/// Every capability trigger, in file order.
#[derive(Debug, Clone)]
pub struct Triggers {
    list: Vec<Trigger>,
}

impl Triggers {
    /// The triggers embedded in Forge.
    pub fn embedded() -> Result<Triggers, ConfigError> {
        let origin = Origin::Embedded(TRIGGERS_NAME);
        let shape = |message: String| ConfigError::Shape { origin: origin.clone(), message };
        let parsed = forge_core::yaml::parse_strict(TRIGGERS)
            .map_err(|source| ConfigError::Yaml { origin: origin.clone(), source })?;
        let list = TriggersFile::deserialize(parsed).map_err(|e| shape(e.to_string()))?.triggers;
        let keepers: BTreeSet<&TriggerId> = list.iter().filter(|t| t.keep.is_some()).map(|t| &t.id).collect();
        for t in &list {
            if t.request.is_some() == t.keep.is_some() {
                return Err(shape(format!("trigger `{}` needs exactly one of `request` and `keep`", t.id)));
            }
            for part in t.request.iter().flatten().flatten() {
                if let Part::Kept { kept, .. } = part
                    && !keepers.contains(kept)
                {
                    return Err(shape(format!("trigger `{}` reads `{kept}`, which keeps nothing", t.id)));
                }
            }
        }
        Ok(Triggers { list })
    }

    /// Every trigger.
    pub fn iter(&self) -> impl Iterator<Item = &Trigger> {
        self.list.iter()
    }

    /// The hook entries the triggers need, one per (event, tools), sorted (spec 09 "Hook entries").
    pub fn entries(&self) -> Vec<TriggerEntry> {
        let set: BTreeSet<TriggerEntry> =
            self.list.iter().map(|t| TriggerEntry { event: t.event.clone(), tools: t.tools.clone() }).collect();
        set.into_iter().collect()
    }

    /// What `call` fires: the requests it makes and the memory after it. A request that is Claude Code's own
    /// message is none (05.22); a `once` value already fired for fires nothing (05.24, 05.25).
    pub fn fire(&self, call: &HookCall<'_>, memory: &TriggerMemory) -> Fired {
        let mut memory = memory.clone();
        let mut requests = Vec::new();
        for t in &self.list {
            if t.event != call.event
                || !(t.tools.is_empty() || call.tool.is_some_and(|x| t.tools.iter().any(|y| y == x)))
            {
                continue;
            }
            let items: Vec<&Value> = match &t.each {
                Some(p) => p.get(call.input).and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
                None => vec![call.input],
            };
            let mut texts = Vec::new();
            for item in items {
                if !t.holds_on(item) {
                    continue;
                }
                let once = t.once.as_ref().and_then(|p| p.text(item));
                if let Some(v) = &once
                    && memory.once.get(&t.id).is_some_and(|s| s.contains(v))
                {
                    continue;
                }
                match (&t.keep, &t.request) {
                    (Some(Keep { key, text }), _) => {
                        if let (Some(k), Some(v)) = (key.text(item), join(text.iter().filter_map(|p| p.text(item)))) {
                            memory.kept.entry(t.id.clone()).or_default().insert(k, v);
                        }
                    }
                    (None, alts) => {
                        let Some(text) = alts.iter().flatten().find_map(|alt| {
                            join(alt.iter().filter_map(|part| match part {
                                Part::Path(p) => p.text(item),
                                Part::Kept { kept, key } => {
                                    let k = key.text(item)?;
                                    memory.kept.get(kept).and_then(|m| m.get(&k)).cloned()
                                }
                            }))
                        }) else {
                            continue;
                        };
                        if is_claude_code_message(&text) {
                            continue;
                        }
                        if let Some(v) = once {
                            memory.once.entry(t.id.clone()).or_default().insert(v);
                        }
                        texts.push(text);
                    }
                }
            }
            if let Some(text) = join(texts.into_iter()) {
                requests.push(Request { trigger: t.id.clone(), text });
            }
        }
        Fired { requests, memory }
    }
}

impl Trigger {
    /// Its `match` and `unless` on one item (or the input).
    fn holds_on(&self, item: &Value) -> bool {
        let is = |p: &DotPath, want: &str| p.get(item).and_then(Value::as_str) == Some(want);
        self.matches.iter().all(|(p, v)| is(p, v)) && !self.unless.iter().any(|(p, v)| is(p, v))
    }
}

/// The parts joined by a blank line; `None` when there is none.
fn join(parts: impl Iterator<Item = String>) -> Option<String> {
    let parts: Vec<String> = parts.collect();
    (!parts.is_empty()).then(|| parts.join(PART_SEPARATOR))
}

//! Capability triggers (05.21–05.28, Formats "triggers.yaml"): the hook events at which Forge asks the capability
//! selector, read from their input. Forge's own data, embedded and parsed once; a trigger either **requests** (its
//! request text is what the task is now) or **keeps** text a later trigger reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use forge_core::keypath::Segments;
use forge_core::text::paragraphs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::digest::is_claude_code_message;
use crate::error::{ConfigError, Origin};

/// The embedded triggers.
const TRIGGERS: &str = include_str!("../data/triggers.yaml");
/// Their name in messages.
const TRIGGERS_NAME: &str = "triggers.yaml";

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

/// The text at a key path of a hook's input (`tool_input.status`): a non-blank string, or a number.
fn text_at(p: &Segments, v: &Value) -> Option<String> {
    match p.get(v)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// One part of a request alternative.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Part {
    /// The text at a path of the input.
    Path(Segments),
    /// The text a keeping trigger kept under the value at `key`.
    Kept { kept: TriggerId, key: Segments },
}

/// What a keeping trigger keeps: the text at `text` under the value at `key`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Keep {
    key: Segments,
    text: Vec<Segments>,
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
    each: Option<Segments>,
    #[serde(default, rename = "match")]
    matches: BTreeMap<Segments, String>,
    request: Option<Vec<Vec<Part>>>,
    keep: Option<Keep>,
    once: Option<Segments>,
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

impl TriggerMemory {
    fn keep(&mut self, trigger: &TriggerId, key: String, text: String) {
        self.kept.entry(trigger.clone()).or_default().insert(key, text);
    }

    fn mark(&mut self, trigger: &TriggerId, value: String) {
        self.once.entry(trigger.clone()).or_default().insert(value);
    }

    /// Adds what `more` keeps and marks, its texts replacing earlier ones of the same key.
    pub fn add(&mut self, more: &TriggerMemory) {
        for (trigger, texts) in &more.kept {
            self.kept.entry(trigger.clone()).or_default().extend(texts.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        for (trigger, values) in &more.once {
            self.once.entry(trigger.clone()).or_default().extend(values.iter().cloned());
        }
    }
}

/// What a hook call fired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fired {
    /// The requests made, in trigger order.
    pub requests: Vec<Request>,
    /// What the call kept and marked: empty when nothing was.
    pub added: TriggerMemory,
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
        let mut added = TriggerMemory::default();
        let mut requests = Vec::new();
        for t in self.list.iter().filter(|t| t.listens_to(call)) {
            let texts = t.items(call.input).into_iter().filter_map(|item| t.fire_on(item, &mut memory, &mut added));
            if let Some(text) = paragraphs(texts) {
                requests.push(Request { trigger: t.id.clone(), text });
            }
        }
        Fired { requests, added }
    }
}

impl Trigger {
    /// Whether it reads `call`: its event, and one of its tools when it names any.
    fn listens_to(&self, call: &HookCall<'_>) -> bool {
        self.event == call.event
            && (self.tools.is_empty() || call.tool.is_some_and(|x| self.tools.iter().any(|y| y == x)))
    }

    /// The items it reads in `input`: the array at `each`, or the input itself.
    fn items<'v>(&self, input: &'v Value) -> Vec<&'v Value> {
        match &self.each {
            Some(p) => p.get(input).and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
            None => vec![input],
        }
    }

    /// Its `match` on one item (or the input).
    fn holds_on(&self, item: &Value) -> bool {
        let is = |p: &Segments, want: &str| p.get(item).and_then(Value::as_str) == Some(want);
        self.matches.iter().all(|(p, v)| is(p, v))
    }

    /// What it does on one item: a keeping trigger keeps its text, a requesting one gives its request text.
    fn fire_on(&self, item: &Value, memory: &mut TriggerMemory, added: &mut TriggerMemory) -> Option<String> {
        if !self.holds_on(item) {
            return None;
        }
        let once = self.once.as_ref().and_then(|p| text_at(p, item));
        if once.as_ref().is_some_and(|v| memory.once.get(&self.id).is_some_and(|s| s.contains(v))) {
            return None;
        }
        if let Some(Keep { key, text }) = &self.keep {
            if let (Some(k), Some(v)) = (text_at(key, item), paragraphs(text.iter().filter_map(|p| text_at(p, item)))) {
                added.keep(&self.id, k.clone(), v.clone());
                memory.keep(&self.id, k, v);
            }
            return None;
        }
        let text = self.request_text(item, memory).filter(|text| !is_claude_code_message(text))?;
        if let Some(v) = once {
            added.mark(&self.id, v.clone());
            memory.mark(&self.id, v);
        }
        Some(text)
    }

    /// The text of its first request alternative that gives one.
    fn request_text(&self, item: &Value, memory: &TriggerMemory) -> Option<String> {
        let part = |part: &Part| match part {
            Part::Path(p) => text_at(p, item),
            Part::Kept { kept, key } => memory.kept.get(kept)?.get(&text_at(key, item)?).cloned(),
        };
        self.request.iter().flatten().find_map(|alt| paragraphs(alt.iter().filter_map(part)))
    }
}

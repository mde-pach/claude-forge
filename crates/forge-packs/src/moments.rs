//! The moments when the capability engine is asked (§20.5): Forge's own configuration of Claude
//! Code's lifecycle, `lifecycle/moments.yaml`, embedded. The engine knows nothing of any event:
//! a moment says which hook input is one, and where its request comes from.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

/// The built-in moments file.
pub const MOMENTS_YAML: &str = include_str!("../../../lifecycle/moments.yaml");

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    moments: Vec<Moment>,
}

/// One moment.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moment {
    pub id: String,
    /// The Claude Code hook event (`UserPromptSubmit`, `PostToolUse`, `TaskCreated`, …).
    pub event: String,
    /// For a tool event: the tools it is about (the hook entry's matcher).
    #[serde(default)]
    pub tools: Vec<String>,
    /// A path to an array: the moment is read on each of its items.
    #[serde(default)]
    pub each: Option<String>,
    /// Paths and the string each must equal.
    #[serde(default, rename = "match")]
    pub matches: BTreeMap<String, String>,
    /// Paths and a string each must not equal (an absent value is not equal).
    #[serde(default)]
    pub unless: BTreeMap<String, String>,
    /// Alternatives, in order: the first giving text is the request.
    #[serde(default)]
    pub request: Vec<Vec<Source>>,
    /// Text kept for a later moment, instead of a request.
    #[serde(default)]
    pub keep: Option<Keep>,
    /// A path whose value makes the moment hold once per session.
    #[serde(default)]
    pub once: Option<String>,
}

/// Where a piece of text comes from.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Source {
    /// A path in the input (or the item).
    Path(String),
    /// What the moment `kept` kept under the value at `key`.
    Kept { kept: String, key: String },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    pub key: String,
    pub text: Vec<String>,
}

/// What a moment holds on one hook input.
#[derive(Debug, Clone, PartialEq)]
pub enum Held {
    /// Text to keep, under its moment and key.
    Keep { key: String, text: String },
    /// A request for the engine; `once`: its once-per-session key, when it has one.
    Request { text: String, once: Option<String> },
}

/// Parses and checks a moments file.
pub fn parse(yaml: &str) -> Result<Vec<Moment>, String> {
    let v = crate::yaml::parse_strict(yaml)
        .map_err(|e| e.to_string())?
        .value;
    let f: File = serde_json::from_value(v).map_err(|e| e.to_string())?;
    let ids: Vec<&str> = f.moments.iter().map(|m| m.id.as_str()).collect();
    for (i, m) in f.moments.iter().enumerate() {
        if m.id.is_empty() || ids[..i].contains(&m.id.as_str()) {
            return Err(format!("moment {:?}: an empty or repeated id", m.id));
        }
        if m.keep.is_some() != m.request.is_empty() {
            return Err(format!("moment {}: exactly one of keep and request", m.id));
        }
        for s in m.request.iter().flatten() {
            if let Source::Kept { kept, .. } = s
                && !f.moments.iter().any(|o| &o.id == kept && o.keep.is_some())
            {
                return Err(format!(
                    "moment {}: {kept} is not a moment that keeps text",
                    m.id
                ));
            }
        }
    }
    Ok(f.moments)
}

/// The built-in moments.
pub static MOMENTS: LazyLock<Vec<Moment>> =
    LazyLock::new(|| parse(MOMENTS_YAML).expect("lifecycle/moments.yaml"));

/// The value at a dot path, as text (a string, or a number's digits).
pub fn at(v: &Value, path: &str) -> Option<String> {
    let mut cur = v;
    for part in path.split('.') {
        cur = cur.get(part)?;
    }
    match cur {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

impl Moment {
    /// Whether the moment is about this event and tool.
    pub fn about(&self, event: &str, tool: &str) -> bool {
        self.event == event && (self.tools.is_empty() || self.tools.iter().any(|t| t == tool))
    }

    /// What the moment holds on `input` (one per item of `each`). `kept(moment, key)` reads text
    /// an earlier moment kept.
    pub fn read(&self, input: &Value, kept: &dyn Fn(&str, &str) -> Option<String>) -> Vec<Held> {
        let items: Vec<&Value> = match &self.each {
            Some(path) => {
                let mut cur = Some(input);
                for part in path.split('.') {
                    cur = cur.and_then(|c| c.get(part));
                }
                cur.and_then(Value::as_array)
                    .map(|a| a.iter().collect())
                    .unwrap_or_default()
            }
            None => vec![input],
        };
        let join = |parts: Vec<String>| parts.join("\n\n");
        items
            .into_iter()
            .filter(|it| {
                self.matches
                    .iter()
                    .all(|(p, want)| at(it, p).as_deref() == Some(want.as_str()))
                    && self
                        .unless
                        .iter()
                        .all(|(p, not)| at(it, p).as_deref() != Some(not.as_str()))
            })
            .filter_map(|it| {
                if let Some(k) = &self.keep {
                    let key = at(it, &k.key)?;
                    let text = join(k.text.iter().filter_map(|p| at(it, p)).collect());
                    return (!text.is_empty()).then_some(Held::Keep { key, text });
                }
                let text = self.request.iter().find_map(|alt| {
                    let t = join(
                        alt.iter()
                            .filter_map(|s| match s {
                                Source::Path(p) => at(it, p),
                                Source::Kept { kept: m, key } => kept(m, &at(it, key)?),
                            })
                            .collect(),
                    );
                    (!t.is_empty()).then_some(t)
                })?;
                let once = match &self.once {
                    Some(p) => Some(format!("{}:{}", self.id, at(it, p)?)),
                    None => None,
                };
                Some(Held::Request { text, once })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn moment(id: &str) -> &'static Moment {
        MOMENTS.iter().find(|m| m.id == id).unwrap()
    }

    #[test]
    fn the_built_in_moments_read_claude_codes_inputs() {
        let none = |_: &str, _: &str| None;
        let prompt = json!({"hook_event_name": "UserPromptSubmit", "prompt": "Fix it"});
        assert_eq!(
            moment("prompt").read(&prompt, &none),
            [Held::Request {
                text: "Fix it".into(),
                once: None
            }]
        );
        let created = json!({"task_id": "3", "task_subject": "Add the table", "task_description": "For orders."});
        assert_eq!(
            moment("task-created").read(&created, &none),
            [Held::Keep {
                key: "3".into(),
                text: "Add the table\n\nFor orders.".into()
            }]
        );
        let start = json!({"tool_name": "TaskUpdate", "tool_input": {"taskId": "3", "status": "in_progress"}});
        let kept = |m: &str, k: &str| {
            (m == "task-created" && k == "3").then(|| "Add the table".to_string())
        };
        assert_eq!(
            moment("task-start").read(&start, &kept),
            [Held::Request {
                text: "Add the table".into(),
                once: Some("task-start:3".into())
            }]
        );
        let done = json!({"tool_input": {"taskId": "3", "status": "completed"}});
        assert!(moment("task-start").read(&done, &kept).is_empty());
        let plan = json!({"tool_input": {"plan": "1. Add the table"}});
        assert_eq!(
            moment("plan-approved").read(&plan, &none),
            [Held::Request {
                text: "1. Add the table".into(),
                once: None
            }]
        );
        let sub =
            |t: &str| json!({"tool_input": {"subagent_type": t, "prompt": "Find the callers"}});
        assert_eq!(
            moment("subagent-start").read(&sub("Explore"), &none).len(),
            1
        );
        assert!(
            moment("subagent-start")
                .read(&sub("quality-reviewer"), &none)
                .is_empty()
        );
        let failed =
            json!({"tool_input": {"command": "pytest -q", "description": "Run the tests"}});
        assert_eq!(
            moment("command-failed").read(&failed, &none),
            [Held::Request {
                text: "Run the tests".into(),
                once: None
            }]
        );
        let todos = json!({"tool_input": {"todos": [
            {"content": "A", "status": "completed"}, {"content": "B", "status": "in_progress"}]}});
        assert_eq!(
            moment("todo-start").read(&todos, &none),
            [Held::Request {
                text: "B".into(),
                once: Some("todo-start:B".into())
            }]
        );
    }

    #[test]
    fn a_moments_file_is_checked() {
        let bad = |y: &str| parse(y).unwrap_err();
        assert!(bad("moments:\n  - {id: a, event: E}\n").contains("exactly one"));
        assert!(
            bad("moments:\n  - {id: a, event: E, request: [[{kept: b, key: k}]]}\n")
                .contains("not a moment that keeps")
        );
        assert!(bad("moments:\n  - {id: a, event: E, request: [[p]]}\n  - {id: a, event: E, request: [[p]]}\n").contains("repeated"));
        assert!(parse("moments:\n  - {id: a, event: E, request: [[p]], extra: 1}\n").is_err());
    }
}

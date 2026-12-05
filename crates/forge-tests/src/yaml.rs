//! The content of a YAML file a test writes: raw text, or a `serde_json::Value` emitted as block YAML.

use serde_json::Value;

/// One YAML document. Build it from a `&str`/`String` (written as is) or from `json!({...})` (emitted as YAML).
#[derive(Debug, Clone)]
pub struct Doc(String);

impl Doc {
    /// The YAML text.
    pub fn text(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Doc {
    fn from(text: &str) -> Self {
        Doc(dedent(text))
    }
}

impl From<String> for Doc {
    fn from(text: String) -> Self {
        Doc(dedent(&text))
    }
}

impl From<Value> for Doc {
    fn from(value: Value) -> Self {
        Doc(to_yaml(&value))
    }
}

/// Removes the indentation every non-blank line shares, and a leading newline, so a test can indent a raw string
/// with its code. The text ends with one newline.
pub fn dedent(text: &str) -> String {
    let text = text.strip_prefix('\n').unwrap_or(text);
    let indent = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out: String = text
        .lines()
        .map(|l| {
            if l.len() >= indent {
                &l[indent..]
            } else {
                l.trim_start()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// `value` as block YAML. Strings are double-quoted (JSON escapes are valid YAML), so no value is misread.
pub fn to_yaml(value: &Value) -> String {
    let mut out = String::new();
    emit(value, 0, &mut out);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => Value::String(s.clone()).to_string(),
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Object(o) if o.is_empty() => "{}".into(),
        other => other.to_string(),
    }
}

fn is_block(value: &Value) -> bool {
    match value {
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => false,
    }
}

fn emit(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, v) in map {
                let key = Value::String(key.clone()).to_string();
                if is_block(v) {
                    out.push_str(&format!("{pad}{key}:\n"));
                    emit(v, indent + 2, out);
                } else {
                    out.push_str(&format!("{pad}{key}: {}\n", scalar(v)));
                }
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for item in items {
                if is_block(item) {
                    // The item's first line goes after the dash; the rest keep the item's indentation.
                    let mut inner = String::new();
                    emit(item, indent + 2, &mut inner);
                    let inner = inner
                        .strip_prefix(&" ".repeat(indent + 2))
                        .unwrap_or(&inner)
                        .to_string();
                    out.push_str(&format!("{pad}- {inner}"));
                } else {
                    out.push_str(&format!("{pad}- {}\n", scalar(item)));
                }
            }
        }
        other => out.push_str(&format!("{pad}{}\n", scalar(other))),
    }
}

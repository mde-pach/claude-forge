//! The content of a YAML file a test writes: raw text, or a `serde_json::Value` written as JSON (YAML 1.2 reads it).

use serde_json::Value;

/// One YAML document. Build it from a `&str`/`String` (written as is) or from `json!({...})` (written as JSON).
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
    let indent =
        text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    let mut out: String = text
        .lines()
        .map(|l| if l.len() >= indent { &l[indent..] } else { l.trim_start() })
        .collect::<Vec<_>>()
        .join("\n");
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// `value` as YAML: its pretty JSON, which YAML 1.2 reads as the same value.
pub fn to_yaml(value: &Value) -> String {
    let mut out = serde_json::to_string_pretty(value).unwrap_or_else(|e| panic!("a JSON value prints: {e}"));
    out.push('\n');
    out
}

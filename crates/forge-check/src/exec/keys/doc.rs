//! Configuration files as values (04.49): a table taken out of a file read by its format, values shown and
//! compared as text, and the line of a key found for a finding (04.55).

use fancy_regex::Regex;
use forge_packs::model::values::DataFormat;
use serde_json::Value;

/// The table holding the settings: a dotted path (an INI section as it is); `None` when absent.
pub(crate) fn table<'v>(doc: &'v Value, format: DataFormat, table: Option<&str>) -> Option<&'v Value> {
    let Some(t) = table else { return Some(doc) };
    if format == DataFormat::Ini {
        return doc.get(t);
    }
    t.split('.').try_fold(doc, |v, k| v.get(k))
}

/// A value as text: a string as it is, a whole number without a fraction, a list or map as JSON.
pub(crate) fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i.to_string(),
            (_, Some(u)) => u.to_string(),
            _ => match n.as_f64() {
                Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
                _ => n.to_string(),
            },
        },
        other => other.to_string(),
    }
}

/// A value as the agent reads it: `unset` when absent, `{…}` for a map.
pub(crate) fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Array(a)) => format!("[{}]", a.iter().map(|x| show(Some(x))).collect::<Vec<_>>().join(", ")),
        Some(Value::Object(_)) => "{…}".into(),
        Some(x) => text(x),
    }
}

/// A number, from a number or a text holding one.
pub(crate) fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Whether a value reads as on: `true`, or a text `true`, `1`, `yes`, `on`.
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        _ => false,
    }
}

/// The line of `text` that holds `name` as a key (or, with `item`, as a list item), from 1.
pub(crate) fn locate(text: &str, format: DataFormat, name: &str, item: bool) -> Option<u32> {
    if name.is_empty() {
        return None;
    }
    let n = fancy_regex::escape(name);
    let q = r#"["']?"#;
    let pattern = match (format, item) {
        (DataFormat::Json | DataFormat::Jsonc, false) => format!(r#""{n}"\s*:"#),
        (DataFormat::Json | DataFormat::Jsonc, true) => format!(r#""{n}""#),
        (DataFormat::Yaml, false) => format!(r"^\s*(-\s+)?{q}{n}{q}\s*:"),
        (DataFormat::Yaml, true) => {
            format!(r#"(^\s*-\s*{q}{n}{q}\s*(#.*)?$)|([\[,]\s*{q}{n}{q}\s*[\],])"#)
        }
        (DataFormat::Toml, false) => format!(r"(^\s*{q}{n}{q}\s*=)|(^\s*\[.*\b{n}\]\s*$)"),
        (DataFormat::Toml, true) => format!(r#"["']{n}["']"#),
        (DataFormat::Ini | DataFormat::KvLines, false) => {
            format!(r"(?i)(^\s*{n}(\[\])?\s*[=:])|(^\s*\[{n}\]\s*$)")
        }
        (DataFormat::Ini | DataFormat::KvLines, true) | (DataFormat::Text, _) => n.into_owned(),
    };
    let re = Regex::new(&format!("(?m){pattern}")).ok()?;
    let at = re.find(text).ok()??.start();
    u32::try_from(text[..at].matches('\n').count() + 1).ok()
}

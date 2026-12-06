//! Configuration files as values (04.49): each format read into JSON values, a table taken out, values shown and
//! compared as text, and the line of a key found for a finding (04.55).

use fancy_regex::Regex;
use forge_core::ini::{Ini, KeyCase};
use serde::Deserialize;
use serde_json::{Map, Value};

/// A configuration file's format (04.49).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Format {
    /// JSON.
    Json,
    /// JSON with comments and trailing commas.
    Jsonc,
    /// YAML.
    Yaml,
    /// TOML.
    Toml,
    /// Sections of `key = value`: section → key → text.
    Ini,
    /// `key=value` lines: key → text, a key set twice (or `key[]`) a list.
    KvLines,
    /// The first line that is not empty or a `#` comment, as one value.
    Text,
}

/// A file's text as a value.
pub(crate) fn parse(format: Format, text: &str) -> Result<Value, String> {
    match format {
        Format::Json => serde_json::from_str(text).map_err(|e| e.to_string()),
        Format::Jsonc => forge_core::jsonc::parse(text).map_err(|e| e.to_string()),
        Format::Yaml => forge_core::yaml::parse_strict(text).map(|p| p.value).map_err(|e| e.to_string()),
        Format::Toml => forge_core::toml_doc::parse(text).map_err(|e| e.to_string()),
        Format::Ini => Ini::parse(text, KeyCase::Lower).map(|i| i.to_json()).map_err(|e| e.to_string()),
        Format::KvLines => Ok(kv_lines(text)),
        Format::Text => Ok(text
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .find(|l| !l.is_empty())
            .map_or(Value::Null, |l| Value::String(l.to_owned()))),
    }
}

/// `key=value` lines: key → text; a key set more than once (or as `key[]`) → its texts.
fn kv_lines(text: &str) -> Value {
    let mut m: Vec<(String, Vec<String>, bool)> = Vec::new();
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let (k, many) = match k.strip_suffix("[]") {
            Some(k) => (k, true),
            None => (k, false),
        };
        let v = v.trim();
        let quoted =
            v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')));
        let v = if quoted { &v[1..v.len() - 1] } else { v };
        match m.iter_mut().find(|(x, _, _)| x == k) {
            Some(e) => {
                e.1.push(v.to_owned());
                e.2 |= many;
            }
            None => m.push((k.to_owned(), vec![v.to_owned()], many)),
        }
    }
    Value::Object(
        m.into_iter()
            .map(|(k, mut v, many)| {
                let v = if v.len() == 1 && !many {
                    Value::String(v.remove(0))
                } else {
                    Value::Array(v.into_iter().map(Value::String).collect())
                };
                (k, v)
            })
            .collect::<Map<String, Value>>(),
    )
}

/// The table holding the settings: a dotted path (an INI section as it is); `None` when absent.
pub(crate) fn table<'v>(doc: &'v Value, format: Format, table: Option<&str>) -> Option<&'v Value> {
    let Some(t) = table else { return Some(doc) };
    if format == Format::Ini {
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
pub(crate) fn locate(text: &str, format: Format, name: &str, item: bool) -> Option<u32> {
    if name.is_empty() {
        return None;
    }
    let n = fancy_regex::escape(name);
    let q = r#"["']?"#;
    let pattern = match (format, item) {
        (Format::Json | Format::Jsonc, false) => format!(r#""{n}"\s*:"#),
        (Format::Json | Format::Jsonc, true) => format!(r#""{n}""#),
        (Format::Yaml, false) => format!(r"^\s*(-\s+)?{q}{n}{q}\s*:"),
        (Format::Yaml, true) => {
            format!(r#"(^\s*-\s*{q}{n}{q}\s*(#.*)?$)|([\[,]\s*{q}{n}{q}\s*[\],])"#)
        }
        (Format::Toml, false) => format!(r"(^\s*{q}{n}{q}\s*=)|(^\s*\[.*\b{n}\]\s*$)"),
        (Format::Toml, true) => format!(r#"["']{n}["']"#),
        (Format::Ini | Format::KvLines, false) => {
            format!(r"(?i)(^\s*{n}(\[\])?\s*[=:])|(^\s*\[{n}\]\s*$)")
        }
        (Format::Ini | Format::KvLines, true) | (Format::Text, _) => n.into_owned(),
    };
    let re = Regex::new(&format!("(?m){pattern}")).ok()?;
    let at = re.find(text).ok()??.start();
    u32::try_from(text[..at].matches('\n').count() + 1).ok()
}

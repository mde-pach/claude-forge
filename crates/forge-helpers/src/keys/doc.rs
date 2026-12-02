//! Config files as values (§6.2 `keys`): each format read into JSON values, a table taken out,
//! values shown and compared as text, and a line found for a finding.

use forge_packs::keys::KeysFormat;
use serde_json::{Map, Value};

use crate::util::{Ini, parse_jsonc, parse_toml, parse_yaml};

/// The format a file name implies: the builtin data `config-formats` (§6.4), by the file's name,
/// else by `*.<extension>`.
pub fn format_of(path: &str) -> Option<KeysFormat> {
    static FORMATS: std::sync::LazyLock<std::collections::BTreeMap<String, KeysFormat>> =
        std::sync::LazyLock::new(|| {
            forge_packs::builtin_data::read("config-formats", None).unwrap_or_default()
        });
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|x| x.1).unwrap_or("");
    FORMATS
        .get(name)
        .or_else(|| FORMATS.get(&format!("*.{ext}")))
        .copied()
}

/// A file's text as a value.
pub fn parse(format: KeysFormat, text: &str) -> Result<Value, String> {
    match format {
        KeysFormat::Json => serde_json::from_str(text).map_err(|e| e.to_string()),
        KeysFormat::Jsonc => parse_jsonc(text),
        KeysFormat::Yaml => parse_yaml(text),
        KeysFormat::Toml => parse_toml(text),
        KeysFormat::Ini => ini(text),
        KeysFormat::KvLines => Ok(kv_lines(text)),
        KeysFormat::Text => Ok(text
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .find(|l| !l.is_empty())
            .map_or(Value::Null, |l| Value::String(l.to_owned()))),
    }
}

/// An INI file: section → key → text (keys lowercased, as configparser reads them).
fn ini(text: &str) -> Result<Value, String> {
    let p = Ini::parse(text)?;
    let mut out = Map::new();
    for (sect, _) in &p.sections {
        let entries: Map<String, Value> = p
            .items(sect)
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        out.insert(sect.clone(), Value::Object(entries));
    }
    Ok(Value::Object(out))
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
        let v = if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"'))
                || (v.starts_with('\'') && v.ends_with('\'')))
        {
            &v[1..v.len() - 1]
        } else {
            v
        };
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
            .collect(),
    )
}

/// The table holding the settings: a dotted path (an INI section as it is); None when absent.
pub fn table<'v>(doc: &'v Value, format: KeysFormat, table: Option<&str>) -> Option<&'v Value> {
    let Some(t) = table else { return Some(doc) };
    if format == KeysFormat::Ini {
        return doc.get(t);
    }
    let mut v = doc;
    for k in t.split('.') {
        v = v.get(k)?;
    }
    Some(v)
}

pub use forge_packs::keys::path::text;

/// A value as the agent reads it: `unset` when absent, `{…}` for a map.
pub fn show(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "unset".into(),
        Some(Value::Array(a)) => format!(
            "[{}]",
            a.iter()
                .map(|x| show(Some(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(Value::Object(_)) => "{…}".into(),
        Some(x) => text(x),
    }
}

/// A number, from a number or a text holding one.
pub fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(_) => None,
        _ => None,
    }
}

/// Whether a value reads as on: `true`, or a text `true`, `1`, `yes`, `on`.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(
            s.trim().to_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        ),
        _ => false,
    }
}

/// The line of `text` that holds `name` as a key (or, with `item`, as a list item), from 1.
pub fn locate(text: &str, format: KeysFormat, name: &str, item: bool) -> Option<u32> {
    if name.is_empty() {
        return None;
    }
    let n = regex::escape(name);
    let q = r#"["']?"#;
    let pattern = match (format, item) {
        (KeysFormat::Json | KeysFormat::Jsonc, false) => format!(r#""{n}"\s*:"#),
        (KeysFormat::Json | KeysFormat::Jsonc, true) => format!(r#""{n}""#),
        (KeysFormat::Yaml, false) => format!(r"^\s*(-\s+)?{q}{n}{q}\s*:"),
        (KeysFormat::Yaml, true) => {
            format!(r#"(^\s*-\s*{q}{n}{q}\s*(#.*)?$)|([\[,]\s*{q}{n}{q}\s*[\],])"#)
        }
        (KeysFormat::Toml, false) => format!(r"(^\s*{q}{n}{q}\s*=)|(^\s*\[.*\b{n}\]\s*$)"),
        (KeysFormat::Toml, true) => format!(r#"["']{n}["']"#),
        (KeysFormat::Ini | KeysFormat::KvLines, false) => {
            format!(r"(?i)(^\s*{n}(\[\])?\s*[=:])|(^\s*\[{n}\]\s*$)")
        }
        (KeysFormat::Ini | KeysFormat::KvLines, true) | (KeysFormat::Text, _) => n.clone(),
    };
    let re = regex::Regex::new(&format!("(?m){pattern}")).ok()?;
    let at = re.find(text)?.start();
    let line = text[..at].matches('\n').count() + 1;
    u32::try_from(line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats_read_as_values() {
        assert_eq!(
            parse(KeysFormat::KvLines, "a=1\nb[]=x\nc = \"y\"\na=2\n# c\n").unwrap(),
            json!({"a": ["1", "2"], "b": ["x"], "c": "y"})
        );
        assert_eq!(
            parse(KeysFormat::Text, "# node\n\nv22.1\n").unwrap(),
            json!("v22.1")
        );
        let ini = parse(KeysFormat::Ini, "[pytest]\naddopts = -ra\n").unwrap();
        assert_eq!(
            table(&ini, KeysFormat::Ini, Some("pytest")),
            Some(&json!({"addopts": "-ra"}))
        );
        assert_eq!(text(&json!(3.0)), "3");
        assert_eq!(show(None), "unset");
        assert_eq!(
            locate(
                "{\n  \"a\": {\n    \"b\": 1\n  }\n}",
                KeysFormat::Json,
                "b",
                false
            ),
            Some(3)
        );
        assert_eq!(
            locate("x:\n  - a\n  - 'b'\n", KeysFormat::Yaml, "b", true),
            Some(3)
        );
        assert_eq!(
            locate("[tool.x]\ny = 1\n", KeysFormat::Toml, "y", false),
            Some(2)
        );
    }
}

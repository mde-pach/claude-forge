//! Config file formats as JSON values, the one reading every crate shares: TOML (dates as
//! strings), YAML (its first document, anchors resolved; 1.2, as Bun.YAML reads it) and JSON
//! with comments and trailing commas. (The position-keeping JSONC parser, for edits in place, is
//! [`crate::jsonc`].)

use serde_json::Value;

/// TOML as a JSON value (dates become strings).
pub fn parse_toml(text: &str) -> Result<Value, String> {
    let v: toml::Table = toml::from_str(text).map_err(|e| e.message().to_owned())?;
    Ok(toml_to_json(toml::Value::Table(v)))
}

/// A TOML value as JSON.
pub fn toml_to_json(v: toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(a) => Value::Array(a.into_iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => {
            Value::Object(t.into_iter().map(|(k, v)| (k, toml_to_json(v))).collect())
        }
    }
}

/// YAML's first document as a JSON value (none: null); a key that is not a string is its text.
pub fn parse_yaml(text: &str) -> Result<Value, String> {
    use saphyr::{LoadableYamlNode, YamlOwned};
    let docs = YamlOwned::load_from_str(text).map_err(|e| e.to_string())?;
    Ok(docs.into_iter().next().map_or(Value::Null, yaml_to_json))
}

fn yaml_to_json(y: saphyr::YamlOwned) -> Value {
    use saphyr::{ScalarOwned, YamlOwned};
    match y {
        YamlOwned::Value(s) => match s {
            ScalarOwned::Null => Value::Null,
            ScalarOwned::Boolean(b) => Value::Bool(b),
            ScalarOwned::Integer(i) => Value::from(i),
            ScalarOwned::FloatingPoint(f) => {
                serde_json::Number::from_f64(f.into_inner()).map_or(Value::Null, Value::Number)
            }
            ScalarOwned::String(s) => Value::String(s),
        },
        YamlOwned::Sequence(s) => Value::Array(s.into_iter().map(yaml_to_json).collect()),
        YamlOwned::Mapping(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let key = match yaml_to_json(k) {
                        Value::String(s) => s,
                        Value::Number(n) => js_number(&n),
                        other => other.to_string(),
                    };
                    (key, yaml_to_json(v))
                })
                .collect(),
        ),
        YamlOwned::Tagged(_, inner) => yaml_to_json(*inner),
        YamlOwned::Representation(s, _, _) => Value::String(s),
        _ => Value::Null,
    }
}

/// A number as JavaScript writes it (`1.0` → `1`).
fn js_number(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e21 => format!("{}", f as i64),
        _ => n.to_string(),
    }
}

/// JSON with comments and trailing commas.
pub fn parse_jsonc(text: &str) -> Result<Value, String> {
    let mut s = String::with_capacity(text.len());
    let b = text.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' && i + 1 < b.len() {
                s.push_str(&text[i..i + 2 + utf8_extra(b[i + 1])]);
                i += 2 + utf8_extra(b[i + 1]);
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if text[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if text[i..].starts_with("/*") {
            i = text[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
            continue;
        }
        let w = 1 + utf8_extra(c);
        s.push_str(&text[i..i + w]);
        i += w;
    }
    static TRAILING: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r",(\s*[}\]])").expect("regex"));
    let s = TRAILING.replace_all(&s, "$1");
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

fn utf8_extra(lead: u8) -> usize {
    match lead {
        0xF0.. => 3,
        0xE0.. => 2,
        0xC0.. => 1,
        _ => 0,
    }
}

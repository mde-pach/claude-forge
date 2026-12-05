//! The settings of the rules enforced for the project, merged into Forge's file of each tool's
//! settings (`.forge/tools/<file>`, §11.1): the TOML snippets under the tool's table, and the
//! JSON ones as the members of one object.

use toml::{Table, Value};

/// A snippet as TOML: a `[table] key = value` line is the table's header, then the entry.
fn parse(snippet: &str) -> Option<Table> {
    let mut text = String::new();
    for line in snippet.lines() {
        let l = line.trim();
        match l.strip_prefix('[').and_then(|r| r.split_once(']')) {
            Some((name, rest)) if !rest.trim().is_empty() && !name.contains(['"', '{']) => {
                text.push_str(&format!("[{name}]\n{}\n", rest.trim()));
            }
            _ => {
                text.push_str(l);
                text.push('\n');
            }
        }
    }
    text.parse::<Table>().ok()
}

/// `from` merged into `into`: tables deeply, arrays joined (each item once), else `from` wins.
fn merge(into: &mut Table, from: Table) {
    for (k, v) in from {
        match (into.get_mut(&k), v) {
            (Some(Value::Table(a)), Value::Table(b)) => merge(a, b),
            (Some(Value::Array(a)), Value::Array(b)) => {
                for item in b {
                    if !a.contains(&item) {
                        a.push(item);
                    }
                }
            }
            (_, v) => {
                into.insert(k, v);
            }
        }
    }
}

/// The table at a dotted key, if there is one.
fn table_at<'a>(t: &'a Table, key: &str) -> Option<&'a Table> {
    let mut at = t;
    for k in key.split('.') {
        at = at.get(k)?.as_table()?;
    }
    Some(at)
}

/// Forge's file of a tool's settings in TOML (§11.1): `base`, then the settings each snippet holds
/// under `table` (`tool.ruff`), merged: tables deeply, arrays joined. `None`: nothing to write.
pub fn toml_file<'a>(
    table: &str,
    base: Option<&str>,
    snippets: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let mut config = match base {
        Some(b) => b.parse::<Table>().ok()?,
        None => Table::new(),
    };
    for sn in snippets {
        let Some(t) = parse(sn) else { continue };
        if let Some(settings) = table_at(&t, table) {
            merge(&mut config, settings.clone());
        }
    }
    (!config.is_empty()).then(|| toml::to_string(&config).ok())?
}

/// Forge's file of a tool's settings in JSON (§11.1): `base`, then each snippet (the members of
/// one object, `"rules": {…}`), merged: objects deeply, arrays joined (each item once), any
/// other value replaced.
pub fn json_object<'a>(
    base: Option<&'a str>,
    snippets: impl IntoIterator<Item = &'a str>,
) -> serde_json::Map<String, serde_json::Value> {
    fn deep(
        into: &mut serde_json::Map<String, serde_json::Value>,
        from: serde_json::Map<String, serde_json::Value>,
    ) {
        for (k, v) in from {
            match (into.get_mut(&k), v) {
                (Some(serde_json::Value::Object(a)), serde_json::Value::Object(b)) => deep(a, b),
                (Some(serde_json::Value::Array(a)), serde_json::Value::Array(b)) => {
                    for item in b {
                        if !a.contains(&item) {
                            a.push(item);
                        }
                    }
                }
                (_, v) => {
                    into.insert(k, v);
                }
            }
        }
    }
    let mut out = serde_json::Map::new();
    for text in base.into_iter().chain(snippets) {
        let wrapped = format!("{{{text}}}");
        if let Ok(serde_json::Value::Object(o)) = serde_json::from_str(&wrapped) {
            deep(&mut out, o);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Snippets merge under the tool's table: tables deeply, arrays joined once each, after the
    // adapter's base.
    #[test]
    fn toml_snippets_merge_after_the_base() {
        let f = toml_file(
            "tool.ruff",
            Some("[lint]\nselect = [\"F\"]\n"),
            [
                "[tool.ruff.lint] extend-select = [\"ERA001\"]",
                "[tool.ruff.lint] extend-select = [\"ERA001\", \"T201\"]",
                "[tool.ruff.lint.flake8-tidy-imports.banned-api]\n\"pytz\".msg = \"use zoneinfo\"",
                "[tool.ty.rules] deprecated = \"error\"",
            ],
        )
        .unwrap();
        let t: Table = f.parse().unwrap();
        assert_eq!(t["lint"]["select"].as_array().unwrap().len(), 1);
        assert_eq!(
            t["lint"]["extend-select"],
            Value::Array(vec!["ERA001".into(), "T201".into()])
        );
        assert_eq!(
            t["lint"]["flake8-tidy-imports"]["banned-api"]["pytz"]["msg"].as_str(),
            Some("use zoneinfo")
        );
        assert!(t.get("rules").is_none());
    }

    #[test]
    fn json_snippets_merge_deeply() {
        let o = json_object(
            None,
            [
                "\"linter\": {\"rules\": {\"style\": {\"useImportType\": \"error\"}}}",
                "\"linter\": {\"rules\": {\"style\": {\"useExportType\": \"error\"}}}",
            ],
        );
        assert_eq!(
            serde_json::Value::Object(o),
            serde_json::json!({"linter": {"rules": {"style": {"useImportType": "error", "useExportType": "error"}}}})
        );
    }
}

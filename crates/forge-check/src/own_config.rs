//! Forge's own config of a tool, for a project that does not configure it (§11.2, the adapter's
//! `own_config: {from: snippets}`): the adapter's baseline codes, plus what the active tool
//! targets' snippets add (codes, banned APIs, …), as TOML settings the tool takes on its
//! command line (ruff's `--config` overrides). The snippets' `extend-<select>` codes join the
//! select key: ruff 0.17 drops an `extend-select` override given next to a `select` one.

use forge_packs::adapter::OwnConfig;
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

/// A key as TOML writes it: bare when it can be, else quoted.
fn key(k: &str) -> String {
    if !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        k.to_string()
    } else {
        Value::String(k.to_string()).to_string()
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

/// The select key split into its table ("" at the top) and its name, and its `extend-` sibling.
fn select_parts(oc: &OwnConfig) -> Option<(String, String, String)> {
    let key = &oc.select.as_ref()?.key;
    let (parent, last) = key.rsplit_once('.').unwrap_or(("", key));
    Some((
        parent.to_string(),
        last.to_string(),
        format!("extend-{last}"),
    ))
}

/// Moves `extend` codes (at the top and in `parent`) into `parent.select`, each once; with no
/// select key there, they stay `extend` of `parent` when `keep`.
fn join_extend(config: &mut Table, parent: &str, select: &str, extend: &str, keep: bool) {
    let mut extra: Vec<Value> = Vec::new();
    if let Some(Value::Array(a)) = config.remove(extend) {
        extra.extend(a);
    }
    let lint = if parent.is_empty() {
        Some(config)
    } else {
        match config.get_mut(parent) {
            Some(Value::Table(t)) => Some(t),
            _ => None,
        }
    };
    let Some(lint) = lint else { return };
    if let Some(Value::Array(a)) = lint.remove(extend) {
        extra.extend(a);
    }
    match lint.get_mut(select) {
        Some(Value::Array(sel)) => {
            for v in extra {
                if !sel.contains(&v) {
                    sel.push(v);
                }
            }
        }
        _ if keep && !extra.is_empty() => {
            lint.insert(extend.into(), Value::Array(extra));
        }
        _ => {}
    }
}

/// Forge's config from the active rules' snippets: one setting per table below the select
/// key's (`lint.extend-select = [...]`, `lint.flake8-tidy-imports = { banned-api = {...} }`),
/// since the tool does not merge two overrides of the same table.
pub fn overrides<'a>(oc: &OwnConfig, snippets: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut config = Table::new();
    let parts = select_parts(oc);
    if let (Some(sel), Some((parent, last, _))) = (&oc.select, &parts) {
        let codes = Value::Array(
            sel.baseline
                .iter()
                .map(|c| Value::String(c.clone()))
                .collect(),
        );
        if parent.is_empty() {
            config.insert(last.clone(), codes);
        } else {
            let mut t = Table::new();
            t.insert(last.clone(), codes);
            config.insert(parent.clone(), Value::Table(t));
        }
    }
    let table = oc.table.as_deref().unwrap_or_default();
    for sn in snippets {
        let Some(t) = parse(sn) else { continue };
        if let Some(settings) = table_at(&t, table) {
            merge(&mut config, settings.clone());
        }
    }
    if let Some((parent, last, extend)) = &parts {
        join_extend(&mut config, parent, last, extend, false);
    }
    let flat = parts.map(|(p, _, _)| p).unwrap_or_default();
    let mut out = Vec::new();
    for (k, v) in &config {
        match v {
            Value::Table(inner) if !flat.is_empty() && *k == flat => {
                for (k2, v2) in inner {
                    out.push(format!("{}.{} = {v2}", key(k), key(k2)));
                }
            }
            _ => out.push(format!("{} = {v}", key(k))),
        }
    }
    out
}

/// A config file of the tool's for a project: `template` (an `init/` file) with what the active
/// rules' snippets need merged in (codes into the select key, banned APIs, …), so the file
/// selects every code a rule expects however the template drifted. `None`: a template that is
/// not TOML.
pub fn file_config<'a>(
    oc: &OwnConfig,
    template: &str,
    snippets: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let mut config: Table = template.parse().ok()?;
    let table = oc.table.as_deref().unwrap_or_default();
    for sn in snippets {
        let Some(t) = parse(sn) else { continue };
        if let Some(settings) = table_at(&t, table) {
            merge(&mut config, settings.clone());
        }
    }
    if let Some((parent, last, extend)) = select_parts(oc) {
        join_extend(&mut config, &parent, &last, &extend, true);
    }
    toml::to_string(&config).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ruff() -> OwnConfig {
        forge_packs::adapter::Adapter::builtin("ruff")
            .unwrap()
            .own_config
            .clone()
            .unwrap()
    }

    #[test]
    fn snippets_merge_into_one_override_per_table() {
        let o = overrides(
            &ruff(),
            [
                "[tool.ruff.lint] extend-select = [\"S307\"]",
                "[tool.ruff.lint]\nextend-select = [\"TID251\"]\n\n[tool.ruff.lint.flake8-tidy-imports.banned-api]\n\"pytz\".msg = \"use zoneinfo.ZoneInfo\"\n",
                "[tool.ruff.lint]\nextend-select = [\"TID251\"]\n\n[tool.ruff.lint.flake8-tidy-imports.banned-api]\n\"imp\".msg = \"removed\"\n",
                "not toml",
            ],
        );
        assert_eq!(
            o,
            vec![
                "lint.select = [\"E4\", \"E7\", \"E9\", \"F\", \"S307\", \"TID251\"]".to_string(),
                "lint.flake8-tidy-imports = { banned-api = { pytz = { msg = \"use zoneinfo.ZoneInfo\" }, imp = { msg = \"removed\" } } }".to_string(),
            ]
        );
    }

    #[test]
    fn a_file_config_selects_what_the_rules_expect() {
        let text = file_config(
            &ruff(),
            "line-length = 100\n\n[lint]\nselect = [\"E\", \"F\"]\n",
            [
                "[tool.ruff.lint] extend-select = [\"T201\"]",
                "[tool.ruff.lint]\nextend-select = [\"TID251\"]\n\n[tool.ruff.lint.flake8-tidy-imports.banned-api]\n\"pytz\".msg = \"use zoneinfo.ZoneInfo\"\n",
            ],
        )
        .unwrap();
        let t: Table = text.parse().unwrap();
        assert_eq!(t["line-length"].as_integer(), Some(100));
        let select: Vec<&str> = t["lint"]["select"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert_eq!(select, ["E", "F", "T201", "TID251"]);
        assert_eq!(
            t["lint"]["flake8-tidy-imports"]["banned-api"]["pytz"]["msg"].as_str(),
            Some("use zoneinfo.ZoneInfo")
        );
    }

    #[test]
    fn without_snippets_the_baseline() {
        assert_eq!(
            overrides(&ruff(), []),
            vec!["lint.select = [\"E4\", \"E7\", \"E9\", \"F\"]".to_string()]
        );
    }
}

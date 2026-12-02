//! The generic file edits an offer step declares (§3.5), which `forge apply` makes and a
//! `keys` target's `setup` makes on a file the turn created (§6.2): each only adds, never changes a value
//! the project set, and returns `None` when there is nothing to add or the file's shape is not
//! the one it understands.

use forge_packs::offer::Lines;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::Value;

/// `toml`: the keys `table` lacks, as `key = value` lines under its `[table]` header, else in a
/// new table at the end (the file created when `text` is empty). The result must read as TOML.
pub fn toml_keys(text: &str, table: &str, keys: &IndexMap<String, String>) -> Option<String> {
    let doc: toml::Table = text.parse().ok()?;
    let mut at: Option<&toml::Table> = Some(&doc);
    for seg in table.split('.') {
        at = at.and_then(|t| t.get(seg)).and_then(|v| v.as_table());
    }
    let missing: Vec<String> = keys
        .iter()
        .filter(|(k, _)| at.is_none_or(|t| !t.contains_key(k.as_str())))
        .map(|(k, v)| format!("{k} = {v}"))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let head = format!("[{table}]");
    let header = text.lines().position(|l| l.trim().replace(' ', "") == head);
    let out = match header {
        Some(i) => {
            let mut lines: Vec<&str> = text.lines().collect();
            for (n, m) in missing.iter().enumerate() {
                lines.insert(i + 1 + n, m);
            }
            let mut t = lines.join("\n");
            t.push('\n');
            t
        }
        None => {
            let mut t = text.trim_end().to_string();
            if !t.is_empty() {
                t.push_str("\n\n");
            }
            t.push_str(&head);
            t.push('\n');
            for m in &missing {
                t.push_str(m);
                t.push('\n');
            }
            t
        }
    };
    out.parse::<toml::Table>().ok().map(|_| out)
}

/// `json`: `"key": value` inserted first in the top-level object, its formatting kept (the
/// first member's indentation), where it has neither `key` nor one of `unless`.
pub fn json_key(text: &str, key: &str, value: &str, unless: &[String]) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    let o = v.as_object()?;
    if o.contains_key(key) || unless.iter().any(|k| o.contains_key(k)) {
        return None;
    }
    let open = text.find('{')?;
    let rest = &text[open + 1..];
    let entry = format!("{}: {value}", serde_json::to_string(key).ok()?);
    let new = if o.is_empty() {
        let close = open + 1 + rest.find('}')?;
        format!("{}{{\n  {entry}\n}}{}", &text[..open], &text[close + 1..])
    } else {
        let ws: String = rest.chars().take_while(|c| c.is_whitespace()).collect();
        let indent = ws.rsplit('\n').next().unwrap_or("");
        let sep = if ws.contains('\n') {
            format!("\n{indent}")
        } else {
            " ".to_string()
        };
        format!("{}{{{sep}{entry},{}", &text[..open], rest)
    };
    serde_json::from_str::<Value>(&new).ok().map(|_| new)
}

/// A line as compared: trimmed; with `patterns` (ignore files), without a leading `/` unless it
/// is an exception (`!`).
fn norm(l: &str, patterns: bool) -> &str {
    let t = l.trim();
    if patterns && !t.starts_with('!') {
        t.trim_start_matches('/')
    } else {
        t
    }
}

/// `lines`: the groups' lines the file (`None`: there is none yet) lacks, appended, after a
/// blank line and the header when there is one.
pub fn lines(text: Option<&str>, l: &Lines) -> Option<String> {
    let t = text.unwrap_or("");
    let matches = |re: &str| Regex::new(re).is_ok_and(|r| r.is_match(t));
    if l.skip.as_deref().is_some_and(matches) {
        return None;
    }
    let have: Vec<&str> = t.lines().map(|x| norm(x, l.patterns)).collect();
    let mut add: Vec<&str> = Vec::new();
    for g in &l.groups {
        if g.unless.as_deref().is_some_and(matches) {
            continue;
        }
        for line in &g.add {
            let bare = line.trim_start_matches("**/");
            let present = have
                .iter()
                .any(|h| *h == norm(line, l.patterns) || (l.patterns && *h == bare));
            if !present && !add.contains(&line.as_str()) {
                add.push(line);
            }
        }
    }
    if add.is_empty() {
        return None;
    }
    let mut out = t.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if let Some(h) = &l.header {
        if !t.is_empty() {
            out.push('\n');
        }
        out.push_str(h);
        out.push('\n');
    }
    for a in add {
        out.push_str(a);
        out.push('\n');
    }
    Some(out)
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

/// `yaml_items`: `block` after the last line of each item of the top-level block list `list`
/// that has no `key`, at the item's keys' indentation. `None`: every item has it, or a file of
/// another shape (no block list under a top-level `list:`, or a result that does not read back
/// with `key` on every item).
pub fn yaml_items(text: &str, list: &str, key: &str, block: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let head_line = format!("{list}:");
    let head = lines.iter().position(|l| l.trim_end() == head_line)?;
    // the items: from the first to the first line back at the top level
    let end = lines[head + 1..]
        .iter()
        .position(|l| {
            !l.trim().is_empty() && indent(l) == 0 && !l.starts_with('#') && !l.starts_with('-')
        })
        .map_or(lines.len(), |i| head + 1 + i);
    let first = (head + 1..end).find(|&i| lines[i].trim_start().starts_with("- "))?;
    let item = indent(lines[first]);
    let starts: Vec<usize> = (first..end)
        .filter(|&i| indent(lines[i]) == item && lines[i].trim_start().starts_with("- "))
        .collect();
    let at = item + 2;
    let key_line = format!("{key}:");
    let mut inserts: Vec<(usize, String)> = Vec::new();
    for (n, &s) in starts.iter().enumerate() {
        let stop = starts.get(n + 1).copied().unwrap_or(end);
        let has = lines[s..stop].iter().enumerate().any(|(j, l)| {
            let k = if j == 0 {
                &l[item + 2..]
            } else {
                l.get(at..).unwrap_or("")
            };
            (j == 0 || indent(l) == at) && k.starts_with(&key_line)
        });
        if has {
            continue;
        }
        let last = (s..stop).rev().find(|&i| !lines[i].trim().is_empty())?;
        let pad = " ".repeat(at);
        let body: Vec<String> = block.lines().map(|b| format!("{pad}{b}")).collect();
        inserts.push((last, body.join("\n")));
    }
    if inserts.is_empty() {
        return None;
    }
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        out.push_str(l);
        out.push('\n');
        if let Some((_, t)) = inserts.iter().find(|(at, _)| *at == i) {
            out.push_str(t);
            out.push('\n');
        }
    }
    // it reads back with `key` on every item
    use saphyr::{LoadableYamlNode, Yaml};
    let docs = Yaml::load_from_str(&out).ok()?;
    let items = docs.first()?.as_mapping_get(list)?.as_sequence()?;
    items
        .iter()
        .all(|u| u.as_mapping_get(key).is_some())
        .then_some(out)
}

/// The lines of an INI file's section: (its header line, its end line exclusive).
pub fn ini_section(text: &str, section: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let head = lines
        .iter()
        .position(|l| l.trim() == format!("[{section}]"))?;
    let end = lines[head + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| head + 1 + i);
    Some((head, end))
}

/// Each key of an INI section: (key, first line, last line of its value).
pub fn ini_keys(lines: &[&str], head: usize, end: usize) -> Vec<(String, usize, usize)> {
    let key = regex::Regex::new(r"^([A-Za-z0-9_.-]+)\s*[=:]").expect("regex");
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate().take(end).skip(head + 1) {
        if let Some(c) = key.captures(l) {
            out.push((c[1].to_string(), i, i));
        } else if (l.starts_with(' ') || l.starts_with('\t'))
            && !l.trim().is_empty()
            && let Some(last) = out.last_mut()
            && last.2 + 1 == i
        {
            last.2 = i;
        }
    }
    out
}

/// The value of an INI key whose lines are `first..=last`: the text after `=` or `:`, then its
/// continuation lines, trimmed, one per line.
pub fn ini_value(lines: &[&str], first: usize, last: usize) -> String {
    let head = lines[first]
        .split_once(['=', ':'])
        .map_or("", |(_, v)| v)
        .trim();
    let mut parts = vec![head.to_string()];
    parts.extend(lines[first + 1..=last].iter().map(|l| l.trim().to_string()));
    parts.retain(|p| !p.is_empty());
    parts.join("\n")
}


/// `t` with `items` inserted as the first members of the object or array whose opening bracket
/// ends at `at`: on lines of their own, indented as the next line, when the members are on lines
/// of their own; inline otherwise. `sep` follows each one but the last of an empty object
/// (`","`; JSON's last member takes none).
pub fn insert_members(t: &str, at: usize, items: &[String], sep: &str) -> String {
    let rest = &t[at..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let next = &rest[spaces..];
    let empty = next.starts_with(['}', ']']);
    let (insert, skip) = if empty {
        (format!(" {} ", items.join(", ")), spaces)
    } else if next.starts_with('\n') || next.starts_with("\r\n") {
        let line = next.trim_start_matches(['\r', '\n']);
        let mut indent: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        if line.trim_start().starts_with(['}', ']']) {
            indent.push_str("  ");
            let last = items.len() - 1;
            let text: String = items
                .iter()
                .enumerate()
                .map(|(i, x)| format!("\n{indent}{x}{}", if i < last { "," } else { sep }))
                .collect();
            (text, 0)
        } else {
            let text: String = items.iter().map(|i| format!("\n{indent}{i},")).collect();
            (text, 0)
        }
    } else {
        (format!(" {},", items.join(", ")), 0)
    };
    format!("{}{insert}{}", &t[..at], &t[at + skip..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_packs::offer::LineGroup;

    fn keys(kv: &[(&str, &str)]) -> IndexMap<String, String> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn toml_adds_the_missing_keys_under_the_header_or_in_a_new_table() {
        let k = keys(&[
            ("exclude-newer", "\"7 days\""),
            ("required-version", "\">=1\""),
        ]);
        assert_eq!(
            toml_keys(
                "[project]\nname = \"x\"\n\n[tool.uv]\npackage = false\n",
                "tool.uv",
                &k
            )
            .unwrap(),
            "[project]\nname = \"x\"\n\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=1\"\npackage = false\n"
        );
        assert_eq!(
            toml_keys("[project]\nname = \"x\"\n", "tool.uv", &k).unwrap(),
            "[project]\nname = \"x\"\n\n[tool.uv]\nexclude-newer = \"7 days\"\nrequired-version = \">=1\"\n"
        );
        // a value the project set stays; nothing missing, nothing to do
        let some = "[tool.uv]\nexclude-newer = \"3 days\"\n";
        assert_eq!(
            toml_keys(some, "tool.uv", &k).unwrap(),
            "[tool.uv]\nrequired-version = \">=1\"\nexclude-newer = \"3 days\"\n"
        );
        assert!(toml_keys(&toml_keys(some, "tool.uv", &k).unwrap(), "tool.uv", &k).is_none());
        assert!(toml_keys("not = = toml", "tool.uv", &k).is_none());
        // a new file; a value with a comment
        let k = keys(&[("minimumReleaseAge", "604800 # 7 days")]);
        assert_eq!(
            toml_keys("", "install", &k).unwrap(),
            "[install]\nminimumReleaseAge = 604800 # 7 days\n"
        );
        // a table written with dotted keys gets nothing (it would be defined twice)
        assert!(toml_keys("install.exact = true\n", "install", &k).is_none());
    }

    #[test]
    fn json_inserts_a_key_first_keeping_the_formatting() {
        let v = "{\"packageManager\": {\"name\": \"npm\"}}";
        assert_eq!(
            json_key("{\n  \"name\": \"shop\"\n}\n", "devEngines", v, &[]).unwrap(),
            "{\n  \"devEngines\": {\"packageManager\": {\"name\": \"npm\"}},\n  \"name\": \"shop\"\n}\n"
        );
        assert_eq!(
            json_key("{}\n", "devEngines", v, &[]).unwrap(),
            "{\n  \"devEngines\": {\"packageManager\": {\"name\": \"npm\"}}\n}\n"
        );
        let unless = vec!["packageManager".to_string()];
        assert!(json_key("{\"packageManager\": \"npm@11\"}", "devEngines", v, &unless).is_none());
        assert!(json_key("{\"devEngines\": {}}", "devEngines", v, &[]).is_none());
        assert!(json_key("[]", "devEngines", v, &[]).is_none());
    }

    fn secrets() -> Lines {
        Lines {
            file: Some(".dockerignore".into()),
            per: None,
            header: Some("# Secrets".into()),
            skip: Some(r"(?m)^[ \t]*/*\*\*?[ \t]*$".into()),
            patterns: true,
            groups: vec![
                LineGroup {
                    add: vec!["**/.env".into(), "!**/.env.example".into()],
                    unless: Some(r"(?m)^[ \t]*(?:[^#\s][^\n]*)?\.env".into()),
                },
                LineGroup {
                    add: vec!["**/*.key".into(), "**/id_rsa".into(), "**/.netrc".into()],
                    unless: None,
                },
            ],
        }
    }

    #[test]
    fn lines_adds_what_is_missing() {
        let l = secrets();
        assert_eq!(
            lines(None, &l).unwrap(),
            "# Secrets\n**/.env\n!**/.env.example\n**/*.key\n**/id_rsa\n**/.netrc\n"
        );
        // a .env line of the project's is its choice; `/id_rsa` and `*.key` are had
        assert_eq!(
            lines(Some(".git\n.env*\n*.key\n/id_rsa"), &l).unwrap(),
            ".git\n.env*\n*.key\n/id_rsa\n\n# Secrets\n**/.netrc\n"
        );
        // a commented .env is no choice
        assert!(lines(Some("# .env\n"), &l).unwrap().contains("**/.env\n"));
        assert!(
            lines(
                Some("**/.env\n!**/.env.example\n*.key\nid_rsa\n.netrc\n"),
                &l
            )
            .is_none()
        );
        // an allow-list: nothing goes in that it does not name
        assert!(lines(Some("*\n!src\n"), &l).is_none());
        // a key=value file: the key in any form is had
        let npmrc = Lines {
            file: Some(".npmrc".into()),
            per: None,
            header: None,
            skip: None,
            patterns: false,
            groups: vec![LineGroup {
                add: vec!["min-release-age=7".into()],
                unless: Some(r"(?m)^\s*min-release-age\s*=".into()),
            }],
        };
        assert_eq!(
            lines(Some("registry=x"), &npmrc).unwrap(),
            "registry=x\nmin-release-age=7\n"
        );
        assert!(lines(Some("min-release-age = 3\n"), &npmrc).is_none());
    }

    #[test]
    fn yaml_items_adds_a_block_to_each_item_without_the_key() {
        let block = "cooldown:\n  default-days: 7";
        let text = "version: 2\nupdates:\n  - package-ecosystem: \"npm\"\n    directory: \"/\"\n    schedule:\n      interval: \"weekly\"\n\n  - package-ecosystem: \"github-actions\"\n    directory: \"/\"\n    cooldown:\n      default-days: 3\n    schedule:\n      interval: \"weekly\"\n";
        assert_eq!(
            yaml_items(text, "updates", "cooldown", block).unwrap(),
            "version: 2\nupdates:\n  - package-ecosystem: \"npm\"\n    directory: \"/\"\n    schedule:\n      interval: \"weekly\"\n    cooldown:\n      default-days: 7\n\n  - package-ecosystem: \"github-actions\"\n    directory: \"/\"\n    cooldown:\n      default-days: 3\n    schedule:\n      interval: \"weekly\"\n"
        );
        let flush = "version: 2\nupdates:\n- package-ecosystem: pip\n  directory: /\n  schedule: {interval: daily}\nregistries: {}\n";
        assert_eq!(
            yaml_items(flush, "updates", "cooldown", block).unwrap(),
            "version: 2\nupdates:\n- package-ecosystem: pip\n  directory: /\n  schedule: {interval: daily}\n  cooldown:\n    default-days: 7\nregistries: {}\n"
        );
        assert!(yaml_items("version: 2\nupdates: []\n", "updates", "cooldown", block).is_none());
        assert!(
            yaml_items(
                "version: 2\nupdates:\n  - package-ecosystem: pip\n    cooldown: {default-days: 5}\n",
                "updates",
                "cooldown",
                block
            )
            .is_none()
        );
    }
}

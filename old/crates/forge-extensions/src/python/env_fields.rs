//! pydantic-settings' fields, for `forge_env_example_py` (the core: [`crate::support::env`]).

use std::collections::{BTreeMap, HashSet};

use crate::support::env::{Field, Settings};
use crate::support::util::re;

/// pydantic-settings' BaseSettings classes.
pub const SETTINGS: Settings = Settings {
    fits: |text| text.contains("BaseSettings"),
    fields: fields_py,
};

fn class_name(line: &str) -> String {
    re(r"^class[ \t]+([A-Za-z0-9_]*)")
        .captures(line)
        .map(|c| c[1].to_owned())
        .unwrap_or_default()
}

/// `forge_env_fields_py`: the fields of each pydantic-settings BaseSettings subclass
/// (env_prefix, alias, case_sensitive applied). Fields with AliasChoices / AliasPath are left
/// out.
fn fields_py(text: &str) -> Vec<Field> {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    // the class bodies' lines: (index, class, indent, body indent)
    let mut body_lines = vec![];
    let mut cls = String::new();
    let mut body: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if re(r"^class[ \t]").is_match(line) {
            cls = if re(r"\(.*BaseSettings.*\)[ \t]*:").is_match(line) {
                class_name(line)
            } else {
                String::new()
            };
            body = None;
            continue;
        }
        if re(r"^[^ \t#]").is_match(line) {
            cls.clear();
            continue;
        }
        if cls.is_empty() || re(r"^[ \t]*(#|$)").is_match(line) {
            continue;
        }
        let ind = line.len() - line.trim_start_matches([' ', '\t']).len();
        let b = *body.get_or_insert(ind);
        body_lines.push((i, cls.clone(), ind, b));
    }
    let mut prefix: BTreeMap<String, String> = BTreeMap::new();
    let mut sensitive: HashSet<String> = HashSet::new();
    for (i, cls, _, _) in &body_lines {
        let line = lines[*i];
        if let Some(c) = re(r#"env_prefix[ \t]*=[ \t]*["']([^"']*)["']"#).captures(line) {
            prefix.insert(cls.clone(), c[1].to_owned());
        }
        if re(r"case_sensitive[ \t]*=[ \t]*True").is_match(line) {
            sensitive.insert(cls.clone());
        }
    }
    let mut out = vec![];
    for (i, cls, ind, b) in body_lines {
        let line = lines[i];
        if ind != b {
            continue;
        }
        let Some(c) = re(r"^[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*:(.*)$").captures(line) else {
            continue;
        };
        let (name, rest) = (&c[1], &c[2]);
        if name == "model_config" || re(r"ClassVar|AliasChoices|AliasPath").is_match(rest) {
            continue;
        }
        let mut key = format!("{}{name}", prefix.get(&cls).map_or("", |p| p.as_str()));
        if let Some(a) =
            re(r#"(?:validation_alias|alias)[ \t]*=[ \t]*["']([^"']+)["']"#).captures(rest)
        {
            key = a[1].to_owned();
        }
        if !sensitive.contains(&cls) {
            key = key.to_uppercase();
        }
        let mut required = true;
        if let Some(m) = re(r"[ \t]=(?:[ \t]|$)").find(rest) {
            let v = rest[m.end()..].trim_start_matches([' ', '\t']);
            required = false;
            if re(r"^(?:[A-Za-z_]+\.)?Field\(").is_match(v) {
                let v = re(r"^[^(]*\([ \t]*").replace(v, "");
                if re(r"^(?:\.\.\.|\))").is_match(&v)
                    || (re(r"^[a-z_]+[ \t]*=").is_match(&v)
                        && !re(r"default(?:_factory)?[ \t]*=").is_match(&v))
                {
                    required = true;
                }
            }
        }
        out.push(Field {
            line: i + 1,
            key,
            required,
            class: cls,
        });
    }
    out
}

//! `env-example-py`: a pydantic-settings class's fields in a changed file are in the `.env` template next to it
//! (the core: [`crate::support::env_template`]).

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::{Registry, kind};

use crate::support::env_template::{self, Default, Field, Settings};
use crate::support::{Call, regex, respond};

/// Registers `env-example-py`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("env-example-py", |req, ports| {
        respond(req, ports, |c: &Call<'_>| env_template::check(c, &SETTINGS))
    });
}

/// pydantic-settings' `BaseSettings` classes.
const SETTINGS: Settings = Settings { fits: |text| text.contains("BaseSettings"), fields };

/// A line of a settings class's body.
struct BodyLine {
    index: usize,
    class: String,
    indent: usize,
    body_indent: usize,
}

/// The fields of each `BaseSettings` subclass (`env_prefix`, `alias`, `case_sensitive` applied); fields with
/// `AliasChoices` or `AliasPath` are left out.
fn fields(text: &str) -> Vec<Field> {
    let lines: Vec<&str> = text.lines().map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let body = body_lines(&lines);
    let mut prefix: BTreeMap<&str, String> = BTreeMap::new();
    let mut sensitive: BTreeSet<&str> = BTreeSet::new();
    for b in &body {
        let line = lines[b.index];
        if let Some(c) = regex!(r#"env_prefix[ \t]*=[ \t]*["']([^"']*)["']"#).captures(line) {
            prefix.insert(&b.class, c[1].to_owned());
        }
        if regex!(r"case_sensitive[ \t]*=[ \t]*True").is_match(line) {
            sensitive.insert(&b.class);
        }
    }
    let mut out = Vec::new();
    for b in body.iter().filter(|b| b.indent == b.body_indent) {
        let Some(c) = regex!(r"^[ \t]*([A-Za-z_][A-Za-z0-9_]*)[ \t]*:(.*)$").captures(lines[b.index]) else {
            continue;
        };
        let (name, rest) = (&c[1], &c[2]);
        if name == "model_config" || regex!(r"ClassVar|AliasChoices|AliasPath").is_match(rest) {
            continue;
        }
        let mut key = format!("{}{name}", prefix.get(b.class.as_str()).map_or("", String::as_str));
        if let Some(a) = regex!(r#"(?:validation_alias|alias)[ \t]*=[ \t]*["']([^"']+)["']"#).captures(rest) {
            key = a[1].to_owned();
        }
        if !sensitive.contains(b.class.as_str()) {
            key = key.to_uppercase();
        }
        out.push(Field { line: b.index, key, default: default_of(rest), class: b.class.clone() });
    }
    out
}

/// The lines of the settings classes' bodies.
fn body_lines(lines: &[&str]) -> Vec<BodyLine> {
    let mut out = Vec::new();
    let mut class = String::new();
    let mut body_indent: Option<usize> = None;
    for (index, line) in lines.iter().enumerate() {
        if regex!(r"^class[ \t]").is_match(line) {
            class = if regex!(r"\(.*BaseSettings.*\)[ \t]*:").is_match(line) {
                regex!(r"^class[ \t]+([A-Za-z0-9_]*)").captures(line).map(|c| c[1].to_owned()).unwrap_or_default()
            } else {
                String::new()
            };
            body_indent = None;
            continue;
        }
        if regex!(r"^[^ \t#]").is_match(line) {
            class.clear();
            continue;
        }
        if class.is_empty() || regex!(r"^[ \t]*(#|$)").is_match(line) {
            continue;
        }
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let body_indent = *body_indent.get_or_insert(indent);
        out.push(BodyLine { index, class: class.clone(), indent, body_indent });
    }
    out
}

/// Whether a field's annotation and value (`: int = 3`, `: str = Field(...)`) give it a default.
fn default_of(rest: &str) -> Default {
    let Some(m) = regex!(r"[ \t]=(?:[ \t]|$)").find(rest) else {
        return Default::Required;
    };
    let v = rest[m.end()..].trim_start_matches([' ', '\t']);
    if !regex!(r"^(?:[A-Za-z_]+\.)?Field\(").is_match(v) {
        return Default::Defaulted;
    }
    let v = regex!(r"^[^(]*\([ \t]*").replace(v, "");
    let required = regex!(r"^(?:\.\.\.|\))").is_match(&v)
        || (regex!(r"^[a-z_]+[ \t]*=").is_match(&v) && !regex!(r"default(?:_factory)?[ \t]*=").is_match(&v));
    if required { Default::Required } else { Default::Defaulted }
}

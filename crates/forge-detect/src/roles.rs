//! File roles' effective patterns (§15.4): each role's defaults, replaced by what the tool's
//! own declarative config says (data only, never code), then changed by forge.yaml
//! (`files: {<role>: {set | add}}`). The roles, their defaults and how their configs are read
//! are pack data ([`forge_packs::roles::RoleDefs`]); this module is the generic reader.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex;
use forge_packs::model::{
    OneOrMany, Role, RoleChange, RoleInvalid, RoleNearest, RolePart, RolePathBase, RoleSource,
    RoleSplit, RoleValue, RoleValueKind, Rule, Target, TypeSpec, WhereCondition,
};
use forge_packs::roles::{RoleDefs, is_role, role_ref, roles_of_rule};
use serde::Serialize;
use serde_json::Value;

use crate::deps::{parse_toml, read_json};

pub const FORGE_DEFAULT: &str = "forge default";
pub const FORGE_YAML: &str = "forge.yaml";

/// A pattern of a role and where it comes from: "forge default", the tool's config file, or "forge.yaml".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RolePattern {
    pub glob: String,
    pub exclude: bool,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct EffectiveRole {
    pub patterns: Vec<RolePattern>,
    /// What the tool's config said that Forge could not use.
    pub notes: Vec<String>,
}

impl EffectiveRole {
    /// The patterns as glob-list entries ("!" before an exclusion).
    pub fn globs(&self) -> Vec<String> {
        self.patterns
            .iter()
            .map(|p| {
                if p.exclude {
                    format!("!{}", p.glob)
                } else {
                    p.glob.clone()
                }
            })
            .collect()
    }
}

pub type Roles = BTreeMap<String, EffectiveRole>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleError(pub String);

impl std::fmt::Display for RoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RoleError {}

struct Part {
    patterns: Vec<String>,
    source: String,
}

fn part(patterns: Vec<String>, source: &str) -> Part {
    Part {
        patterns,
        source: source.to_string(),
    }
}

/// What role configs read: the repository and its files.
pub struct RoleInputs<'a> {
    pub repo: &'a Path,
    pub files: &'a [String],
}

impl RoleInputs<'_> {
    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.repo.join(rel)).ok()
    }
}

/// An INI file's sections: name → key → value (continuation lines joined with a space).
pub fn parse_ini(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    static HEAD: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^\s*\[([^\]]+)\]\s*$").expect("regex"));
    static KV: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^([^=:]+?)\s*[=:]\s*(.*)$").expect("regex"));
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut section: Option<String> = None;
    let mut last: Option<String> = None;
    for raw in text.lines() {
        let t = raw.trim_start();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if let Some(c) = HEAD.captures(raw) {
            let name = c[1].trim().to_string();
            out.entry(name.clone()).or_default();
            section = Some(name);
            last = None;
            continue;
        }
        let Some(s) = &section else { continue };
        let sec = out.get_mut(s).expect("section");
        if raw.starts_with(char::is_whitespace)
            && let Some(l) = &last
        {
            let v = format!("{} {}", sec.get(l).cloned().unwrap_or_default(), raw.trim());
            sec.insert(l.clone(), v.trim().to_string());
            continue;
        }
        if let Some(c) = KV.captures(raw) {
            let k = c[1].trim().to_string();
            sec.insert(k.clone(), c[2].trim().to_string());
            last = Some(k);
        }
    }
    out
}

/// A path from a config file, relative to the repository: "./x/", "%(here)s/x" → "x".
fn clean_path(p: &str, base: &str) -> Option<String> {
    let s = p.trim();
    let s = s
        .strip_prefix("%(here)s/")
        .or_else(|| s.strip_prefix("%(here)s\\"))
        .or_else(|| s.strip_prefix("%(here)s"))
        .unwrap_or(s)
        .replace('\\', "/");
    if s.is_empty()
        || s.starts_with('/')
        || (s.len() > 1 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic())
        || s.contains("%(")
    {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split('/').chain(s.split('/')) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            x => parts.push(x),
        }
    }
    Some(parts.join("/"))
}

fn dirname(p: &str) -> String {
    match p.rfind('/') {
        Some(i) => p[..i].to_string(),
        None => String::new(),
    }
}

// ---- reading a role's config (§15.4): generic, the tools' knowledge is the role files'

/// A source as read: what it is shown as, the file paths are relative to, its content.
struct Doc {
    label: String,
    file: String,
    value: Value,
}

fn regex(re: &str) -> Option<regex::Regex> {
    // validated when the role loaded
    regex::Regex::new(re).ok()
}

/// A dotted key: `*` is every entry, `a|b` the first of them present. A key with `*` gives
/// the list of what it reached.
pub(crate) fn navigate(doc: &Value, key: &str) -> Option<Value> {
    let mut at = vec![doc.clone()];
    let mut many = false;
    for seg in key.split('.') {
        let mut next = Vec::new();
        for v in &at {
            if seg == "*" {
                match v {
                    Value::Object(m) => next.extend(m.values().cloned()),
                    Value::Array(a) => next.extend(a.iter().cloned()),
                    _ => {}
                }
            } else if let Some(x) = seg.split('|').find_map(|k| v.get(k)) {
                next.push(x.clone());
            }
        }
        many |= seg == "*";
        at = next;
    }
    if many {
        Some(Value::Array(at))
    } else {
        at.into_iter().next()
    }
}

fn read_source(inputs: &RoleInputs, s: &RoleSource) -> Option<Doc> {
    if let Some(path) = &s.exists {
        return inputs.repo.join(path).exists().then(|| Doc {
            label: path.clone(),
            file: path.clone(),
            value: Value::String(path.clone()),
        });
    }
    let file = s.file.as_ref()?;
    let text = inputs.text(file)?;
    let value = if let Some(section) = &s.ini {
        let sections = parse_ini(&text);
        let found = sections.get(section);
        if found.is_none() && !s.even_empty {
            return None;
        }
        Value::Object(
            found
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                .collect(),
        )
    } else if let Some(keys) = s.toml.as_ref().or(s.json.as_ref()).or(s.yaml.as_ref()) {
        let doc = if s.toml.is_some() {
            parse_toml(&text).ok()?
        } else if s.yaml.is_some() {
            parse_yaml(&text)?
        } else {
            crate::jsonc::parse(&text).ok()?
        };
        let v = match keys {
            OneOrMany::One(k) if k == "." => doc,
            OneOrMany::One(k) => navigate(&doc, k)?,
            OneOrMany::Many(ks) => {
                // the tables found, merged in order
                let tables: Vec<serde_json::Map<String, Value>> = ks
                    .iter()
                    .filter_map(|k| navigate(&doc, k))
                    .filter_map(|v| v.as_object().cloned())
                    .collect();
                if tables.is_empty() {
                    return None;
                }
                Value::Object(tables.into_iter().flatten().collect())
            }
        };
        let kind_ok = match s.is {
            None => true,
            Some(RoleValueKind::String) => v.is_string(),
            Some(RoleValueKind::List) => v.is_array(),
            Some(RoleValueKind::Table) => v.is_object(),
        };
        if !kind_ok {
            return None;
        }
        v
    } else if let Some(re) = &s.regex {
        let c = regex(re)?.captures(&text)?;
        Value::String(c.get(1).or_else(|| c.get(0))?.as_str().to_string())
    } else {
        Value::String(text)
    };
    Some(Doc {
        label: file.clone(),
        file: file.clone(),
        value,
    })
}

/// A YAML document (its first) as a JSON value; None when it does not parse.
fn parse_yaml(text: &str) -> Option<Value> {
    use saphyr::{LoadableYamlNode, ScalarOwned, YamlOwned};
    fn json(y: YamlOwned) -> Value {
        match y {
            YamlOwned::Value(ScalarOwned::Boolean(b)) => Value::Bool(b),
            YamlOwned::Value(ScalarOwned::Integer(i)) => Value::from(i),
            YamlOwned::Value(ScalarOwned::FloatingPoint(f)) => {
                serde_json::Number::from_f64(f.into_inner()).map_or(Value::Null, Value::Number)
            }
            YamlOwned::Value(ScalarOwned::String(s)) | YamlOwned::Representation(s, _, _) => {
                Value::String(s)
            }
            YamlOwned::Sequence(s) => Value::Array(s.into_iter().map(json).collect()),
            YamlOwned::Mapping(m) => Value::Object(
                m.into_iter()
                    .map(|(k, v)| {
                        let key = match json(k) {
                            Value::String(s) => s,
                            other => other.to_string(),
                        };
                        (key, json(v))
                    })
                    .collect(),
            ),
            YamlOwned::Tagged(_, inner) => json(*inner),
            _ => Value::Null,
        }
    }
    let docs = YamlOwned::load_from_str(text).ok()?;
    Some(docs.into_iter().next().map_or(Value::Null, json))
}

/// A value as read: absent, or its items (`read` whether it was read non-empty, before its
/// default).
struct Read {
    items: Option<Vec<String>>,
    found: bool,
    read: bool,
}

/// The part does not apply: an invalid item of a `fail` value.
struct Failed;

fn split(s: &str, spec: Option<&RoleSplit>, doc: &Doc) -> Vec<String> {
    let whitespace = || s.split_whitespace().map(str::to_owned).collect();
    let Some(spec) = spec else {
        return whitespace();
    };
    if !spec.in_.is_empty() && !spec.in_.contains(&doc.label) {
        return whitespace();
    }
    let sep = match (&spec.sep, &spec.by) {
        (Some(sep), _) => sep.clone(),
        (None, Some(by)) => {
            let chosen = navigate(&doc.value, by)
                .and_then(|v| v.as_str().map(str::to_owned))
                .or_else(|| spec.default.clone())
                .unwrap_or_default();
            spec.map
                .get(&chosen)
                .or(spec.other.as_ref())
                .cloned()
                .unwrap_or_else(|| "whitespace".into())
        }
        (None, None) => "whitespace".into(),
    };
    if sep == "whitespace" {
        whitespace()
    } else {
        s.split(sep.as_str()).map(str::to_owned).collect()
    }
}

/// Every match's capture of the first regular expression, then within each the first
/// match's capture of each next one.
fn captures(text: &str, res: &[String]) -> Vec<String> {
    let group = |c: regex::Captures| c.get(1).or_else(|| c.get(0)).map(|m| m.as_str().to_owned());
    let Some((first, rest)) = res.split_first() else {
        return Vec::new();
    };
    let Some(re) = regex(first) else {
        return Vec::new();
    };
    let mut out: Vec<String> = re.captures_iter(text).filter_map(group).collect();
    for r in rest {
        let Some(re) = regex(r) else {
            return Vec::new();
        };
        out = out
            .iter()
            .filter_map(|t| re.captures(t).and_then(group))
            .collect();
    }
    out
}

fn read_value(
    inputs: &RoleInputs,
    doc: Option<&Doc>,
    spec: &RoleValue,
    notes: &mut Vec<String>,
) -> Result<Read, Failed> {
    let own = spec.from.as_ref().map(|s| read_source(inputs, s));
    let doc = match &own {
        Some(d) => d.as_ref(),
        None => doc,
    };
    let mut raw = doc.and_then(|d| match &spec.key {
        Some(k) => navigate(&d.value, k),
        None => Some(d.value.clone()),
    });
    if let (Some(res), Some(Value::String(text))) = (&spec.regex, &raw) {
        raw = Some(Value::Array(
            captures(text, res.as_slice())
                .into_iter()
                .map(Value::String)
                .collect(),
        ));
    }
    let found = raw.is_some();
    let mut items: Option<Vec<String>> = match (&raw, doc) {
        (Some(raw), Some(doc)) if spec.list => Some(match raw {
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Value::String(s) => split(s, spec.split.as_ref(), doc),
            _ => Vec::new(),
        }),
        (Some(Value::String(s)), _) if !s.is_empty() => Some(vec![s.clone()]),
        (Some(v @ (Value::Bool(_) | Value::Number(_))), _) => Some(vec![v.to_string()]),
        (Some(Value::Array(a)), _) => a.iter().find_map(Value::as_str).map(|s| vec![s.to_owned()]),
        _ => None,
    };
    if let (Some(list), Some(doc)) = (items.as_mut(), doc) {
        let mut kept = Vec::new();
        let mut each: Vec<String> = Vec::new();
        for item in list.drain(..) {
            let item = if spec.skip_empty {
                let t = item.trim();
                if t.is_empty() {
                    continue;
                }
                t.to_string()
            } else {
                item
            };
            match spec.extract.as_deref().and_then(regex) {
                Some(re) => each.extend(
                    re.captures_iter(&item)
                        .filter_map(|c| c.get(1).map(|m| m.as_str().to_owned())),
                ),
                None => each.push(item),
            }
        }
        for item in each {
            match transform(&item, spec, doc) {
                Some(x) if spec.nonempty && x.is_empty() => {}
                Some(x) => kept.push(x),
                None => {
                    if let Some(n) = &spec.note {
                        notes.push(
                            n.replace("{source}", &doc.label)
                                .replace("{value}", &Value::String(item.clone()).to_string())
                                .replace(
                                    "{raw}",
                                    &raw.as_ref().map(Value::to_string).unwrap_or_default(),
                                ),
                        );
                    }
                    if spec.invalid == RoleInvalid::Fail {
                        return Err(Failed);
                    }
                }
            }
        }
        *list = kept;
        if !spec.list && list.is_empty() {
            items = None;
        }
    }
    let read = items.as_ref().is_some_and(|i| !i.is_empty());
    if !read && let Some(d) = &spec.default {
        items = Some(d.as_slice().to_vec());
    }
    Ok(Read { items, found, read })
}

/// An item checked and changed as its value says; None: invalid.
fn transform(item: &str, spec: &RoleValue, doc: &Doc) -> Option<String> {
    if let Some(re) = &spec.matches
        && !regex(re)?.is_match(item)
    {
        return None;
    }
    let mut x = match &spec.strip_prefix {
        Some(p) => item.strip_prefix(p.as_str())?.to_string(),
        None => item.to_string(),
    };
    if spec.module_path {
        x = x.replace('.', "/");
    }
    if let Some(base) = spec.path {
        let base = match base {
            RolePathBase::Repo => String::new(),
            RolePathBase::File => dirname(&doc.file),
        };
        x = clean_path(&x, &base)?;
    }
    if let Some(re) = &spec.dirname_if
        && regex(re)?.is_match(&x)
    {
        x = dirname(&x);
    }
    Some(x)
}

/// The `{name}`s of a template that are values, in order.
fn vars_of(template: &str, names: &dyn Fn(&str) -> bool) -> Vec<String> {
    static VAR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\{([a-z_][a-z0-9_]*)\}").expect("regex"));
    let mut out: Vec<String> = Vec::new();
    for c in VAR.captures_iter(template) {
        if names(&c[1]) && !out.iter().any(|v| v == &c[1]) {
            out.push(c[1].to_string());
        }
    }
    out
}

/// A template with its values substituted: one pattern per combination of list items (the
/// first value outermost); an empty path segment collapses (`{dir}/**` with `dir` "" is `**`).
fn fill(template: &str, values: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let vars = vars_of(template, &|n| values.contains_key(n));
    if vars.is_empty() {
        return vec![template.to_string()];
    }
    let mut out = vec![template.to_string()];
    for v in &vars {
        let needle = format!("{{{v}}}");
        out = out
            .iter()
            .flat_map(|t| values[v].iter().map(|x| t.replace(&needle, x)))
            .collect();
    }
    out.into_iter()
        .map(|p| {
            let (bang, rest) = match p.strip_prefix('!') {
                Some(r) => ("!", r),
                None => ("", p.as_str()),
            };
            let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
            format!("{bang}{}", segs.join("/"))
        })
        .collect()
}

/// Values, `when` and patterns evaluated against one source; None: they do not apply.
fn apply_values(
    inputs: &RoleInputs,
    doc: &Doc,
    values: &indexmap::IndexMap<String, RoleValue>,
    when: &[String],
    templates: &[String],
    notes: &mut Vec<String>,
) -> Option<BTreeMap<String, Vec<String>>> {
    let mut read = BTreeMap::new();
    let mut nonempty = Vec::new();
    for (name, spec) in values {
        let r = read_value(inputs, Some(doc), spec, notes).ok()?;
        if r.read {
            nonempty.push(name.clone());
        }
        if let Some(items) = r.items {
            read.insert(name.clone(), items);
        }
    }
    if !when.is_empty() && !when.iter().any(|w| nonempty.contains(w)) {
        return None;
    }
    let used = templates
        .iter()
        .flat_map(|t| vars_of(t, &|n| values.contains_key(n)));
    for v in used {
        if !read.contains_key(&v) {
            return None;
        }
    }
    Some(read)
}

/// What a config part gives; None: it does not apply.
fn read_part(inputs: &RoleInputs, p: &RolePart, notes: &mut Vec<String>) -> Option<Vec<Part>> {
    if let Some(n) = &p.nearest {
        return nearest(inputs, n, &p.patterns);
    }
    if p.from.is_empty() {
        return Some(vec![part(p.patterns.clone(), FORGE_DEFAULT)]);
    }
    let doc = p.from.iter().find_map(|s| read_source(inputs, s))?;
    for u in &p.unless {
        let mut scratch = Vec::new();
        if read_value(inputs, Some(&doc), &p.values[u], &mut scratch).is_ok_and(|r| r.found) {
            return None;
        }
    }
    let mut templates = p.patterns.clone();
    if let Some(each) = &p.each {
        templates.extend(each.files.iter().cloned());
    }
    let read = apply_values(inputs, &doc, &p.values, &p.when, &templates, notes)?;
    let Some(each) = &p.each else {
        let patterns = p.patterns.iter().flat_map(|t| fill(t, &read)).collect();
        return Some(vec![part(patterns, &doc.label)]);
    };
    let mut files: Vec<String> = Vec::new();
    for entry in each.files.iter().flat_map(|t| fill(t, &read)) {
        if entry.contains(['*', '?', '[', '{']) {
            for f in inputs.files {
                if forge_packs::glob::glob_match(&entry, f) && !files.contains(f) {
                    files.push(f.clone());
                }
            }
        } else if !files.contains(&entry) {
            files.push(entry);
        }
    }
    if let Some(re) = &each.matches {
        let re = regex(re)?;
        files.retain(|f| re.is_match(f));
    }
    let mut out = Vec::new();
    for f in files {
        let Some(text) = inputs.text(&f) else {
            continue;
        };
        let doc = Doc {
            label: f.clone(),
            file: f.clone(),
            value: Value::String(text),
        };
        if let Some(read) = apply_values(
            inputs,
            &doc,
            &each.values,
            &each.when,
            &each.patterns,
            notes,
        ) {
            let patterns = each.patterns.iter().flat_map(|t| fill(t, &read)).collect();
            out.push(part(patterns, &f));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Each manifest whose key equals the value selects its directory, down to the manifests
/// below it that do not (excluded). Templates without `{dir}` are given once.
fn nearest(inputs: &RoleInputs, n: &RoleNearest, templates: &[String]) -> Option<Vec<Part>> {
    let suffix = format!("/{}", n.file);
    let mut manifests: Vec<&String> = inputs
        .files
        .iter()
        .filter(|f| {
            (**f == n.file || f.ends_with(&suffix))
                && !dirname(f)
                    .split('/')
                    .any(|seg| n.skip.iter().any(|s| s == seg))
        })
        .collect();
    manifests.sort();
    let selected: BTreeSet<String> = manifests
        .iter()
        .filter(|f| {
            read_json(&inputs.repo.join(f))
                .and_then(|p| navigate(&p, &n.json))
                .is_some_and(|v| v.as_str() == Some(n.equals.as_str()))
        })
        .map(|f| dirname(f))
        .collect();
    if selected.is_empty() {
        return None;
    }
    let is_dir = |t: &&String| !vars_of(t, &|v| v == "dir").is_empty();
    let with = |d: &str| BTreeMap::from([("dir".to_string(), vec![d.to_string()])]);
    let mut patterns: Vec<String> = templates.iter().filter(|t| !is_dir(t)).cloned().collect();
    for t in templates.iter().filter(is_dir) {
        for d in &selected {
            patterns.extend(fill(t, &with(d)));
        }
    }
    for t in templates.iter().filter(is_dir) {
        for f in &manifests {
            let d = dirname(f);
            if !selected.contains(&d)
                && selected
                    .iter()
                    .any(|e| e.is_empty() || d.starts_with(&format!("{e}/")))
            {
                patterns.extend(fill(t, &with(&d)).into_iter().map(|p| format!("!{p}")));
            }
        }
    }
    Some(vec![part(patterns, &n.file)])
}

/// A role's patterns from the tool's config: the parts that apply, in order; None when none
/// does.
fn from_config(inputs: &RoleInputs, role: &Role, notes: &mut Vec<String>) -> Option<Vec<Part>> {
    let mut out = Vec::new();
    let mut applied = false;
    for p in &role.config {
        match read_part(inputs, p, notes) {
            Some(parts) => {
                applied = true;
                out.extend(parts);
            }
            None if !p.otherwise.is_empty() => {
                applied = true;
                out.push(part(p.otherwise.clone(), FORGE_DEFAULT));
            }
            None => {}
        }
    }
    applied.then_some(out)
}

/// Every role's effective patterns: the defaults (or the tool's config), then forge.yaml.
/// Without inputs, the defaults only.
pub fn resolve_roles(
    defs: &RoleDefs,
    inputs: Option<&RoleInputs>,
    config: Option<&indexmap::IndexMap<String, RoleChange>>,
) -> Result<Roles, RoleError> {
    if let Some(c) = config {
        for name in c.keys() {
            if !is_role(defs, name) {
                return Err(RoleError(format!(
                    "forge.yaml: files: unknown file role \"{name}\" (known: {})",
                    defs.keys()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
        }
    }
    let mut raw: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    let mut notes: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (name, role) in defs {
        let mut n = Vec::new();
        let cfg = config.and_then(|c| c.get(name));
        let mut parts = if let Some(set) = cfg.and_then(|c| c.set.clone()) {
            vec![part(set, FORGE_YAML)]
        } else {
            inputs
                .and_then(|i| from_config(i, role, &mut n))
                .unwrap_or_else(|| vec![part(role.default.clone(), FORGE_DEFAULT)])
        };
        if cfg.and_then(|c| c.set.as_ref()).is_none() {
            // the roles that are part of it: their effective patterns, after its own
            let of: Vec<String> = forge_packs::roles::parts(defs, name)
                .into_iter()
                .map(|p| format!("@{p}"))
                .collect();
            if !of.is_empty() {
                parts.push(part(of, FORGE_DEFAULT));
            }
        }
        if let Some(add) = cfg.and_then(|c| c.add.clone()) {
            parts.push(part(add, FORGE_YAML));
        }
        raw.insert(
            name,
            parts
                .into_iter()
                .flat_map(|p| {
                    let src = p.source;
                    p.patterns.into_iter().map(move |g| (g, src.clone()))
                })
                .collect(),
        );
        notes.insert(name, n);
    }
    let mut done = Roles::new();
    for name in defs.keys() {
        expand(name, defs, &raw, &notes, &mut done, &mut Vec::new())?;
    }
    Ok(done)
}

fn expand(
    name: &str,
    defs: &RoleDefs,
    raw: &BTreeMap<&str, Vec<(String, String)>>,
    notes: &BTreeMap<&str, Vec<String>>,
    done: &mut Roles,
    stack: &mut Vec<String>,
) -> Result<EffectiveRole, RoleError> {
    if let Some(r) = done.get(name) {
        return Ok(r.clone());
    }
    if stack.iter().any(|s| s == name) {
        stack.push(name.to_string());
        return Err(RoleError(format!(
            "file roles: @{} is a cycle",
            stack.join(" -> @")
        )));
    }
    let mut patterns = Vec::new();
    for (glob, source) in &raw[name] {
        match role_ref(glob) {
            None => patterns.push(match glob.strip_prefix('!') {
                Some(g) => RolePattern {
                    glob: g.to_string(),
                    exclude: true,
                    source: source.clone(),
                },
                None => RolePattern {
                    glob: glob.clone(),
                    exclude: false,
                    source: source.clone(),
                },
            }),
            Some((neg, other)) => {
                if !is_role(defs, &other) {
                    return Err(RoleError(format!(
                        "file role {name}: unknown file role \"@{other}\""
                    )));
                }
                stack.push(name.to_string());
                let inner = expand(&other, defs, raw, notes, done, stack)?;
                stack.pop();
                patterns.extend(negate(inner.patterns, neg, &format!("@{name}"))?);
            }
        }
    }
    let role = EffectiveRole {
        patterns: dedupe(patterns),
        notes: notes.get(name).cloned().unwrap_or_default(),
    };
    done.insert(name.to_string(), role.clone());
    Ok(role)
}

fn negate(patterns: Vec<RolePattern>, neg: bool, at: &str) -> Result<Vec<RolePattern>, RoleError> {
    if !neg {
        return Ok(patterns);
    }
    if patterns.iter().any(|p| p.exclude) {
        return Err(RoleError(format!(
            "{at}: a role with exclusions cannot be negated"
        )));
    }
    Ok(patterns
        .into_iter()
        .map(|p| RolePattern { exclude: true, ..p })
        .collect())
}

fn dedupe(patterns: Vec<RolePattern>) -> Vec<RolePattern> {
    let mut seen = BTreeSet::new();
    patterns
        .into_iter()
        .filter(|p| seen.insert(format!("{}{}", if p.exclude { "!" } else { "" }, p.glob)))
        .collect()
}

/// A glob list with its roles expanded; `empty` names the roles that have no file pattern.
pub fn expand_globs(
    globs: &[String],
    roles: &Roles,
) -> Result<(Vec<String>, Vec<String>), RoleError> {
    let mut out: Vec<String> = Vec::new();
    let mut empty = Vec::new();
    for g in globs {
        match role_ref(g) {
            None => {
                if !out.contains(g) {
                    out.push(g.clone());
                }
            }
            Some((neg, name)) => {
                let role = roles
                    .get(&name)
                    .ok_or_else(|| RoleError(format!("unknown file role \"@{name}\"")))?;
                if !role.patterns.iter().any(|p| !p.exclude) {
                    empty.push(name.clone());
                }
                let r = EffectiveRole {
                    patterns: negate(role.patterns.clone(), neg, g)?,
                    notes: Vec::new(),
                };
                for x in r.globs() {
                    if !out.contains(&x) {
                        out.push(x);
                    }
                }
            }
        }
    }
    Ok((out, empty))
}

static MODULE_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^@([a-z][a-z0-9-]*)$").expect("regex"));

fn role_modules(name: &str, roles: &Roles, python: bool) -> Result<Vec<String>, RoleError> {
    static PY_EXT: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\.pyi?$").expect("regex"));
    static TS_EXT: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(\.d)?\.[cm]?[jt]sx?$").expect("regex"));
    let role = roles.get(name).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for p in role.patterns.iter().filter(|p| !p.exclude) {
        if p.glob.contains(['*', '?', '[', '{']) {
            return Err(RoleError(format!(
                "file role @{name} is a where module: its patterns must be files, not globs ({})",
                p.glob
            )));
        }
        out.push(if python {
            let s = PY_EXT.replace(&p.glob, "").into_owned();
            let s = s.strip_suffix("/__init__").unwrap_or(&s);
            let s = s.strip_prefix("src/").unwrap_or(s);
            s.replace('/', ".")
        } else {
            TS_EXT.replace(&p.glob, "").into_owned()
        });
    }
    Ok(out)
}

fn map_where(c: &WhereCondition, roles: &Roles, python: bool) -> Result<WhereCondition, RoleError> {
    let map = |t: &TypeSpec| -> Result<TypeSpec, RoleError> {
        let Some(m) = &t.module else {
            return Ok(t.clone());
        };
        let mut mods = Vec::new();
        for x in m.as_slice() {
            match MODULE_REF
                .captures(x.as_str())
                .ok()
                .flatten()
                .and_then(|c| c.get(1))
            {
                Some(c) => mods.extend(role_modules(c.as_str(), roles, python)?),
                None => mods.push(x.clone()),
            }
        }
        Ok(TypeSpec {
            module: Some(OneOrMany::Many(mods)),
            ..t.clone()
        })
    };
    let specs = |v: &OneOrMany<TypeSpec>| -> Result<OneOrMany<TypeSpec>, RoleError> {
        Ok(match v {
            OneOrMany::One(t) => OneOrMany::One(map(t)?),
            OneOrMany::Many(ts) => OneOrMany::Many(ts.iter().map(map).collect::<Result<_, _>>()?),
        })
    };
    Ok(match c {
        WhereCondition::Not(inner) => {
            WhereCondition::Not(Box::new(map_where(inner, roles, python)?))
        }
        WhereCondition::Deprecated(b) => WhereCondition::Deprecated(*b),
        WhereCondition::Type(v) => WhereCondition::Type(specs(v)?),
        WhereCondition::Declared(v) => WhereCondition::Declared(specs(v)?),
    })
}

/// The rule with its roles replaced by their effective patterns (scope.files, when_changed,
/// config_files, where modules); `empty` lists the roles that leave it without files.
pub fn apply_roles(rule: &Rule, roles: &Roles) -> Result<(Rule, Vec<String>), RoleError> {
    if roles_of_rule(rule).is_empty() {
        return Ok((rule.clone(), Vec::new()));
    }
    let mut empty = BTreeSet::new();
    let mut list = |globs: &[String]| -> Result<Vec<String>, RoleError> {
        let (out, e) = expand_globs(globs, roles)?;
        if globs.iter().any(|g| !g.starts_with('!')) && !out.iter().any(|g| !g.starts_with('!')) {
            empty.extend(e);
        }
        Ok(out)
    };
    let mut r = rule.clone();
    if let Some(files) = &rule.scope.files {
        r.scope.files = Some(list(files)?);
    }
    let python = rule.scope.language == forge_packs::model::Language::Python;
    for t in r.enforce.iter_mut() {
        match t {
            Target::Check(c) => {
                if let Some(w) = &c.when_changed {
                    c.when_changed = Some(list(w)?);
                }
                if let Some(cf) = &c.config_files {
                    c.config_files = Some(expand_globs(cf, roles)?.0);
                }
            }
            Target::AstGrep(a) => {
                if let Some(w) = &a.where_ {
                    let mut m = indexmap::IndexMap::new();
                    for (k, c) in w {
                        m.insert(k.clone(), map_where(c, roles, python)?);
                    }
                    a.where_ = Some(m);
                }
            }
            _ => {}
        }
    }
    Ok((r, empty.into_iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_and_paths() {
        let ini = parse_ini(
            "[alembic]\nscript_location = %(here)s/migrations\nversion_locations = a\n  b\n",
        );
        assert_eq!(ini["alembic"]["script_location"], "%(here)s/migrations");
        assert_eq!(ini["alembic"]["version_locations"], "a b");
        assert_eq!(clean_path("./x/", "").as_deref(), Some("x"));
        assert_eq!(
            clean_path("%(here)s/migrations", "").as_deref(),
            Some("migrations")
        );
        assert_eq!(clean_path("../x", ""), None);
        assert_eq!(clean_path("../gen", "prisma").as_deref(), Some("gen"));
    }

    #[test]
    fn defaults_and_config() {
        let roles = resolve_roles(forge_packs::roles::builtin(), None, None).unwrap();
        assert_eq!(
            roles["env-files"].globs(),
            [
                "**/.env",
                "**/.env.*",
                "!**/.env.example",
                "!**/.env.sample",
                "!**/.env.template",
                "!**/.env.dist"
            ]
        );
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join("alembic.ini"),
            "[alembic]\nscript_location = db\n",
        )
        .unwrap();
        let files: Vec<String> = vec!["alembic.ini".into()];
        let roles = resolve_roles(
            forge_packs::roles::builtin(),
            Some(&RoleInputs {
                repo: t.path(),
                files: &files,
            }),
            None,
        )
        .unwrap();
        assert_eq!(roles["alembic-migrations"].globs(), ["db/versions/**"]);
        assert_eq!(
            roles["alembic-migrations"].patterns[0].source,
            "alembic.ini"
        );
    }

    /// Roles read from a code config's text (Drizzle), from YAML (chart-testing), with a value
    /// a boolean gates and a list `extract` splits.
    #[test]
    fn code_configs_yaml_and_extracted_items() {
        let t = tempfile::tempdir().unwrap();
        let w = |p: &str, s: &str| {
            let f = t.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w(
            "drizzle.config.ts",
            "export default defineConfig({\n  // out: \"./old\",\n  schema: [\"./src/db/a.ts\", './src/db/b/*.ts'],\n  out: \"./src/db/migrations/\",\n  migrations: {\n    schema: \"drizzle\",\n  },\n});\n",
        );
        w("ct.yaml", "chart-dirs:\n  - deploy/charts\n");
        let files: Vec<String> = vec!["drizzle.config.ts".into(), "ct.yaml".into()];
        let inputs = RoleInputs {
            repo: t.path(),
            files: &files,
        };
        let roles = resolve_roles(forge_packs::roles::builtin(), Some(&inputs), None).unwrap();
        assert_eq!(
            roles["drizzle-migrations"].globs(),
            ["src/db/migrations/**"]
        );
        assert_eq!(roles["chart-testing-charts"].globs(), ["deploy/charts/**"]);
        w("ct.yaml", "check-version-increment: false\n");
        let roles = resolve_roles(forge_packs::roles::builtin(), Some(&inputs), None).unwrap();
        assert!(roles["chart-testing-charts"].globs().is_empty());
        w("ct.yaml", "check-version-increment: true\n");
        let roles = resolve_roles(forge_packs::roles::builtin(), Some(&inputs), None).unwrap();
        assert_eq!(roles["chart-testing-charts"].globs(), ["charts/**"]);
        assert_eq!(
            roles["drizzle-schema"].globs(),
            [
                "src/db/a.ts",
                "src/db/b/*.ts",
                "src/db/a.ts/**",
                "src/db/b/*.ts/**"
            ]
        );
    }
}

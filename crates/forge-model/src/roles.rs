//! File roles' effective patterns (spec 03.43–03.52): each role's tool-config parts that apply (else its default
//! files), then the roles `part_of` it, then `forge.yaml`'s change. Computed once per command; every site reads
//! the same patterns.
//!
//! The parts are pack data (kept by the catalog as validated JSON); this module is their one reader.

use std::collections::{BTreeMap, BTreeSet};

use fancy_regex::Regex;
use forge_core::glob::{Dialect, Glob};
use forge_packs::ids::RoleName;
use forge_packs::model::condition::ValueKind;
use forge_packs::model::project::RoleChange;
use forge_packs::model::support::{Role, RoleAnchor, RoleMarker};
use forge_packs::model::values::{DataFormat, Polarity};
use forge_packs::{Catalog, ProjectConfig};
use serde::Deserialize;
use serde_json::Value;

use crate::doc;
use crate::error::FactsError;
use crate::files::{RepoFiles, dirname, has_wildcard};
use crate::units::Units;

/// Where a role pattern comes from (03.50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternSource {
    /// The role file's `files`, or a part that reads nothing (`default`).
    Default,
    /// A tool's configuration file (repository path).
    Config(String),
    /// A role that is `part_of` this one.
    PartOf(RoleName),
    /// `forge.yaml`'s `roles` (07.34).
    ProjectConfig,
}

/// One effective pattern of a role.
#[derive(Debug, Clone)]
pub struct RolePattern {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: String,
    /// What the glob is relative to (03.62): the role's `in` for its own globs, else the repository root.
    pub anchor: RoleAnchor,
    /// Where it comes from.
    pub source: PatternSource,
    compiled: Option<Glob>,
}

/// A role as this repository has it.
#[derive(Debug, Clone)]
pub struct EffectiveRole {
    name: RoleName,
    markers: BTreeSet<RoleMarker>,
    patterns: Vec<RolePattern>,
    notes: Vec<String>,
}

impl EffectiveRole {
    /// Its name.
    pub fn name(&self) -> &RoleName {
        &self.name
    }

    /// Its markers (03.51).
    pub fn markers(&self) -> &BTreeSet<RoleMarker> {
        &self.markers
    }

    /// Its effective patterns, in order.
    pub fn patterns(&self) -> &[RolePattern] {
        &self.patterns
    }

    /// What its tool configs said that Forge could not use (03.47), shown under the role.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Whether the repository path `path` is one of its files: a unit-relative glob is matched against the path
    /// within the deepest unit holding it (03.62).
    pub fn matches(&self, files: &RepoFiles, units: &Units, path: &str) -> bool {
        let unit = units.get(units.of_path(path));
        let dir = unit.dir();
        let within = if dir.is_empty() {
            path
        } else {
            &path[dir.len() + 1..]
        };
        let root_dir = units.get(unit.project_root()).dir();
        let within_root = if root_dir.is_empty() {
            path
        } else {
            &path[root_dir.len() + 1..]
        };
        let hit = |p: Polarity| {
            self.patterns.iter().any(|r| {
                r.polarity == p
                    && r.compiled.as_ref().is_some_and(|g| match r.anchor {
                        RoleAnchor::Repository => g.is_match(path) && files.reaches(&r.glob, path),
                        RoleAnchor::Unit if dir.is_empty() => {
                            g.is_match(path) && files.reaches(&r.glob, path)
                        }
                        RoleAnchor::Unit => {
                            g.is_match(within) && files.reaches(&format!("{dir}/{}", r.glob), path)
                        }
                        RoleAnchor::ProjectRoot if root_dir.is_empty() => {
                            g.is_match(path) && files.reaches(&r.glob, path)
                        }
                        RoleAnchor::ProjectRoot => {
                            g.is_match(within_root)
                                && files.reaches(&format!("{root_dir}/{}", r.glob), path)
                        }
                    })
            })
        };
        hit(Polarity::Include) && !hit(Polarity::Exclude)
    }
}

/// A role's own patterns (before the roles part of it) and the notes its config gave.
type Own<'r> = BTreeMap<&'r RoleName, (Vec<Anchored>, Vec<String>)>;

/// A pattern as written, where it comes from, and what it is relative to.
type Anchored = (String, PatternSource, RoleAnchor);

/// Every role's effective patterns.
#[derive(Debug, Clone, Default)]
pub struct Roles {
    roles: BTreeMap<RoleName, EffectiveRole>,
}

impl Roles {
    /// A role (every role the catalog defines is here, active pack or not: 03.49).
    pub fn get(&self, name: &RoleName) -> Option<&EffectiveRole> {
        self.roles.get(name)
    }

    /// Every role, by name.
    pub fn all(&self) -> impl Iterator<Item = &EffectiveRole> {
        self.roles.values()
    }

    /// The roles carrying a marker.
    pub fn marked(&self, marker: RoleMarker) -> impl Iterator<Item = &EffectiveRole> {
        self.roles
            .values()
            .filter(move |r| r.markers.contains(&marker))
    }

    /// Whether a repository path is a file of some role carrying `marker`.
    pub fn is_marked(
        &self,
        files: &RepoFiles,
        units: &Units,
        marker: RoleMarker,
        path: &str,
    ) -> bool {
        self.marked(marker).any(|r| r.matches(files, units, path))
    }

    /// Computes every role (03.43, 03.48).
    pub(crate) fn compute(
        catalog: &Catalog,
        config: &ProjectConfig,
        files: &RepoFiles,
    ) -> Result<Roles, FactsError> {
        // Each role's own patterns: its config parts that apply, else its files; or forge.yaml's `set`.
        let mut own: Own<'_> = BTreeMap::new();
        for role in catalog.roles() {
            let mut notes = Vec::new();
            let patterns = match config.roles.get(&role.name) {
                Some(RoleChange::Set(globs)) => globs
                    .patterns()
                    .map(|g| (g, PatternSource::ProjectConfig))
                    .collect(),
                _ => from_config(role, files, &mut notes)?.unwrap_or_else(|| {
                    role.files
                        .patterns()
                        .map(|g| (g, PatternSource::Default))
                        .collect()
                }),
            };
            // A role's own globs are relative to its `in`; read and project patterns are repository paths (03.62).
            let patterns = patterns
                .into_iter()
                .map(|(g, source)| {
                    let anchor = match source {
                        PatternSource::Default => role.anchor,
                        _ => RoleAnchor::Repository,
                    };
                    (g, source, anchor)
                })
                .collect();
            own.insert(&role.name, (patterns, notes));
        }
        // Then the roles part of it, by name; then forge.yaml's `add`.
        let mut roles = BTreeMap::new();
        for role in catalog.roles() {
            let mut patterns: Vec<Anchored> = Vec::new();
            let project = |g| (g, PatternSource::ProjectConfig, RoleAnchor::Repository);
            match config.roles.get(&role.name) {
                // `set` replaces them all (03.43).
                Some(RoleChange::Set(globs)) => patterns.extend(globs.patterns().map(project)),
                change => {
                    gather(catalog, &own, &role.name, &mut patterns, &mut Vec::new());
                    if let Some(RoleChange::Add(globs)) = change {
                        patterns.extend(globs.patterns().map(project));
                    }
                }
            }
            let notes = own
                .get(&role.name)
                .map(|(_, n)| n.clone())
                .unwrap_or_default();
            let mut seen = BTreeSet::new();
            let patterns = patterns
                .into_iter()
                .filter(|(g, _, anchor)| seen.insert((g.clone(), *anchor)))
                .map(|(g, source, anchor)| {
                    let (polarity, glob) = match g.strip_prefix('!') {
                        Some(rest) => (Polarity::Exclude, rest.to_owned()),
                        None => (Polarity::Include, g),
                    };
                    let compiled = Glob::new(&glob, Dialect::FILES).ok();
                    RolePattern {
                        polarity,
                        glob,
                        anchor,
                        source,
                        compiled,
                    }
                })
                .collect();
            roles.insert(
                role.name.clone(),
                EffectiveRole {
                    name: role.name.clone(),
                    markers: role.markers.clone(),
                    patterns,
                    notes,
                },
            );
        }
        Ok(Roles { roles })
    }
}

/// A role's own patterns, then those of each role part of it (by name), recursively. `part_of` is acyclic (03.45);
/// the stack only guards the walk.
fn gather(
    catalog: &Catalog,
    own: &Own<'_>,
    name: &RoleName,
    out: &mut Vec<Anchored>,
    stack: &mut Vec<RoleName>,
) {
    if stack.contains(name) {
        return;
    }
    let top = stack.is_empty();
    if let Some((patterns, _)) = own.get(name) {
        out.extend(patterns.iter().map(|(g, s, anchor)| {
            (
                g.clone(),
                if top {
                    s.clone()
                } else {
                    PatternSource::PartOf(name.clone())
                },
                *anchor,
            )
        }));
    }
    stack.push(name.clone());
    for part in catalog.roles().filter(|r| r.part_of.contains(name)) {
        gather(catalog, own, &part.name, out, stack);
    }
    stack.pop();
}

// ---------------------------------------------------------------------------------------------------------------
// Config parts (spec 03 Formats, `roles/<name>.yaml`: Part, Source, Value)

#[derive(Debug, Deserialize)]
struct Part {
    from: Option<Vec<Source>>,
    #[serde(default)]
    values: BTreeMap<String, ValueSpec>,
    #[serde(default)]
    patterns: Vec<String>,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    unless: Vec<String>,
    #[serde(default)]
    otherwise: Vec<String>,
    each: Option<Each>,
    nearest: Option<Nearest>,
}

#[derive(Debug, Deserialize)]
struct Each {
    files: Vec<String>,
    matches: Option<String>,
    values: BTreeMap<String, ValueSpec>,
    #[serde(default)]
    needs: Vec<String>,
    patterns: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Nearest {
    file: String,
    #[serde(default)]
    skip: Vec<String>,
    json: String,
    equals: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn items(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Source {
    file: Option<String>,
    exists: Option<String>,
    ini: Option<String>,
    toml: Option<OneOrMany>,
    json: Option<OneOrMany>,
    yaml: Option<OneOrMany>,
    regex: Option<String>,
    even_empty: Option<bool>,
    is: Option<ValueKindWire>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ValueKindWire {
    String,
    List,
    Table,
    Bool,
    Number,
    Null,
}

impl ValueKindWire {
    fn kind(self) -> ValueKind {
        match self {
            ValueKindWire::String => ValueKind::String,
            ValueKindWire::List => ValueKind::List,
            ValueKindWire::Table => ValueKind::Table,
            ValueKindWire::Bool => ValueKind::Bool,
            ValueKindWire::Number => ValueKind::Number,
            ValueKindWire::Null => ValueKind::Null,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum PathBase {
    Repo,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Invalid {
    #[default]
    Drop,
    Fail,
}

#[derive(Debug, Deserialize)]
struct ValueSpec {
    key: Option<String>,
    from: Option<Source>,
    regex: Option<OneOrMany>,
    list: Option<bool>,
    split: Option<Split>,
    skip_empty: Option<bool>,
    extract: Option<String>,
    matches: Option<String>,
    strip_prefix: Option<String>,
    module_path: Option<bool>,
    here: Option<String>,
    path: Option<PathBase>,
    dirname_if: Option<String>,
    nonempty: Option<bool>,
    default: Option<OneOrMany>,
    #[serde(default)]
    invalid: Invalid,
    note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Split {
    sep: Option<String>,
    by: Option<String>,
    #[serde(default)]
    map: BTreeMap<String, String>,
    other: Option<String>,
    default: Option<String>,
    #[serde(rename = "in", default)]
    in_: Vec<String>,
}

/// A marker field (`list: true`): written only as `true` (R78).
fn on(field: Option<bool>) -> bool {
    field == Some(true)
}

/// A source as read: the file it was read from and its value.
struct Doc {
    file: String,
    value: Value,
}

/// A role's patterns from its config parts: the parts that apply, in order; `None` when none does.
fn from_config(
    role: &Role,
    files: &RepoFiles,
    notes: &mut Vec<String>,
) -> Result<Option<Vec<(String, PatternSource)>>, FactsError> {
    let mut out = Vec::new();
    let mut applied = false;
    for section in &role.config {
        let part: Part =
            serde_json::from_value(section.value().clone()).map_err(|e| FactsError::Section {
                what: "role config part",
                message: format!("{}: {e}", role.name),
            })?;
        match read_part(&part, files, notes) {
            Some(parts) => {
                applied = true;
                out.extend(parts);
            }
            None if !part.otherwise.is_empty() => {
                applied = true;
                out.extend(
                    part.otherwise
                        .iter()
                        .map(|g| (g.clone(), PatternSource::Default)),
                );
            }
            None => {}
        }
    }
    Ok(applied.then_some(out))
}

fn regex(re: &str, notes: &mut Vec<String>) -> Option<Regex> {
    match Regex::new(re) {
        Ok(r) => Some(r),
        Err(e) => {
            notes.push(format!(
                "the regular expression {re:?} does not compile: {e}"
            ));
            None
        }
    }
}

fn read_source(s: &Source, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Doc> {
    if let Some(path) = &s.exists {
        let prefix = format!("{}/", path.trim_end_matches('/'));
        let exists = files.contains(path) || files.paths().iter().any(|f| f.starts_with(&prefix));
        return exists.then(|| Doc {
            file: path.clone(),
            value: Value::String(path.clone()),
        });
    }
    let file = s.file.as_ref()?;
    let text = files.text(file)?;
    let value = if let Some(section) = &s.ini {
        let ini = forge_core::ini::Ini::parse(&text, forge_core::ini::KeyCase::Lower).ok()?;
        if !ini.has_section(section) && s.even_empty != Some(true) {
            return None;
        }
        Value::Object(
            ini.items(section)
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect(),
        )
    } else if let Some((format, keys)) = s
        .toml
        .as_ref()
        .map(|k| (DataFormat::Toml, k))
        .or(s.json.as_ref().map(|k| (DataFormat::Jsonc, k)))
        .or(s.yaml.as_ref().map(|k| (DataFormat::Yaml, k)))
    {
        let parsed = doc::parse(format, &text).ok()?;
        let v = match keys {
            OneOrMany::One(k) if k == "." => parsed,
            OneOrMany::One(k) => doc::navigate(&parsed, k)?,
            OneOrMany::Many(ks) => {
                // The tables found, merged in order.
                let tables: Vec<serde_json::Map<String, Value>> = ks
                    .iter()
                    .filter_map(|k| doc::navigate(&parsed, k))
                    .filter_map(|v| v.as_object().cloned())
                    .collect();
                if tables.is_empty() {
                    return None;
                }
                Value::Object(tables.into_iter().flatten().collect())
            }
        };
        if s.is.is_some_and(|k| !doc::is_kind(&v, k.kind())) {
            return None;
        }
        v
    } else if let Some(re) = &s.regex {
        let c = regex(re, notes)?.captures(text.as_ref()).ok().flatten()?;
        Value::String(c.get(1).or_else(|| c.get(0))?.as_str().to_owned())
    } else {
        Value::String(text.to_string())
    };
    Some(Doc {
        file: file.clone(),
        value,
    })
}

/// A value as read.
struct Read {
    /// Its items; `None` when absent.
    items: Option<Vec<String>>,
    /// Whether its key was in the source.
    found: bool,
    /// Whether it was read non-empty (before its default).
    read: bool,
}

/// An invalid item of a `fail` value: the part does not apply.
struct Failed;

fn split(s: &str, spec: Option<&Split>, doc: &Doc) -> Vec<String> {
    let whitespace = || s.split_whitespace().map(str::to_owned).collect();
    let Some(spec) = spec else {
        return whitespace();
    };
    if !spec.in_.is_empty() && !spec.in_.contains(&doc.file) {
        return whitespace();
    }
    let sep = match (&spec.sep, &spec.by) {
        (Some(sep), _) => sep.clone(),
        (None, Some(by)) => {
            let chosen = doc::navigate(&doc.value, by)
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

/// Every match's capture of the first expression, then within each the first match's capture of each next one.
fn captures(text: &str, res: &[String], notes: &mut Vec<String>) -> Vec<String> {
    let group = |c: fancy_regex::Captures<'_, str>| {
        c.get(1).or_else(|| c.get(0)).map(|m| m.as_str().to_owned())
    };
    let Some((first, rest)) = res.split_first() else {
        return Vec::new();
    };
    let Some(re) = regex(first, notes) else {
        return Vec::new();
    };
    let mut out: Vec<String> = re
        .captures_iter(text)
        .filter_map(Result::ok)
        .filter_map(group)
        .collect();
    for r in rest {
        let Some(re) = regex(r, notes) else {
            return Vec::new();
        };
        out = out
            .iter()
            .filter_map(|t| re.captures(t.as_str()).ok().flatten().and_then(group))
            .collect();
    }
    out
}

fn read_value(
    files: &RepoFiles,
    doc: Option<&Doc>,
    spec: &ValueSpec,
    notes: &mut Vec<String>,
) -> Result<Read, Failed> {
    let own = spec.from.as_ref().map(|s| read_source(s, files, notes));
    let doc = match &own {
        Some(d) => d.as_ref(),
        None => doc,
    };
    let mut raw = doc.and_then(|d| match &spec.key {
        Some(k) => doc::navigate(&d.value, k),
        None => Some(d.value.clone()),
    });
    if let (Some(res), Some(Value::String(text))) = (&spec.regex, &raw) {
        raw = Some(Value::Array(
            captures(text, &res.items(), notes)
                .into_iter()
                .map(Value::String)
                .collect(),
        ));
    }
    let found = raw.is_some();
    let mut items: Option<Vec<String>> = match (&raw, doc) {
        (Some(raw), Some(doc)) if on(spec.list) => Some(match raw {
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
        // A list value gives each of its items (03.46), each checked on its own (03.47).
        (Some(Value::Array(a)), _) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        _ => None,
    };
    if let (Some(list), Some(doc)) = (items.as_mut(), doc) {
        let extract = spec.extract.as_deref().and_then(|re| regex(re, notes));
        let mut each: Vec<String> = Vec::new();
        for item in list.drain(..) {
            let item = if on(spec.skip_empty) {
                let t = item.trim();
                if t.is_empty() {
                    continue;
                }
                t.to_owned()
            } else {
                item
            };
            match &extract {
                Some(re) => each.extend(
                    re.captures_iter(&item)
                        .filter_map(Result::ok)
                        .filter_map(|c| c.get(1).map(|m| m.as_str().to_owned())),
                ),
                None => each.push(item),
            }
        }
        let mut kept = Vec::new();
        for item in each {
            match transform(&item, spec, doc, notes) {
                Some(x) if on(spec.nonempty) && x.is_empty() => {}
                Some(x) => kept.push(x),
                None => {
                    if let Some(n) = &spec.note {
                        notes.push(
                            n.replace("{source}", &doc.file)
                                .replace("{value}", &item)
                                .replace(
                                    "{raw}",
                                    &raw.as_ref().map(Value::to_string).unwrap_or_default(),
                                ),
                        );
                    }
                    if spec.invalid == Invalid::Fail {
                        return Err(Failed);
                    }
                }
            }
        }
        *list = kept;
        if !on(spec.list) && list.is_empty() {
            items = None;
        }
    }
    let read = items.as_ref().is_some_and(|i| !i.is_empty());
    if !read && let Some(d) = &spec.default {
        items = Some(d.items());
    }
    Ok(Read { items, found, read })
}

/// An item checked and changed as its value says; `None`: invalid (03.47).
fn transform(item: &str, spec: &ValueSpec, doc: &Doc, notes: &mut Vec<String>) -> Option<String> {
    if let Some(re) = &spec.matches
        && !regex(re, notes)?.is_match(item).unwrap_or(false)
    {
        return None;
    }
    let mut x = match &spec.strip_prefix {
        Some(p) => item.strip_prefix(p.as_str())?.to_owned(),
        None => item.to_owned(),
    };
    if on(spec.module_path) {
        x = x.replace('.', "/");
    }
    if let Some(here) = &spec.here
        && let Some(rest) = x.trim().strip_prefix(here.as_str())
    {
        x = rest.strip_prefix(['/', '\\']).unwrap_or(rest).to_owned();
    }
    match spec.path {
        Some(base) => {
            let base = match base {
                PathBase::Repo => "",
                PathBase::File => dirname(&doc.file),
            };
            x = repo_path(&x, base)?;
        }
        // A value fills repository patterns (03.62): one that is absolute or leaves the repository is invalid.
        None if !x.is_empty() && repo_path(&x, "").is_none() => return None,
        None => {}
    }
    if let Some(re) = &spec.dirname_if
        && regex(re, notes)?.is_match(&x).unwrap_or(false)
    {
        x = dirname(&x).to_owned();
    }
    Some(x)
}

/// A path from a config file, as a repository path (`./x/` → `x`); `None` when it is absolute or leaves the
/// repository (03.47).
fn repo_path(p: &str, base: &str) -> Option<String> {
    let s = p.trim().replace('\\', "/");
    let drive = s.len() > 1 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic();
    if s.is_empty() || s.starts_with('/') || drive {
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

/// The `{name}`s of a template that `known` accepts, in order, each once.
fn vars_of(template: &str, known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        let name = &after[..end];
        if known(name) && !out.iter().any(|v| v == name) {
            out.push(name.to_owned());
        }
        rest = &after[end + 1..];
    }
    out
}

/// A template with its values put in: one pattern per combination of items (the first value outermost); an
/// empty path segment collapses (`{dir}/**` with `dir` empty is `**`).
fn fill(template: &str, values: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let vars = vars_of(template, &|n| values.contains_key(n));
    if vars.is_empty() {
        return vec![template.to_owned()];
    }
    let mut out = vec![template.to_owned()];
    for v in &vars {
        let needle = format!("{{{v}}}");
        out = out
            .iter()
            .flat_map(|t| {
                values[v]
                    .iter()
                    .map(|x| t.replace(&needle, x))
                    .collect::<Vec<_>>()
            })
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

/// What a part (or its `each`) reads from a source: its values, the values it needs, its templates.
#[derive(Clone, Copy)]
struct Recipe<'a> {
    values: &'a BTreeMap<String, ValueSpec>,
    needs: &'a [String],
    templates: &'a [String],
}

/// Values, `needs` and templates against one source; `None`: they do not apply.
fn apply_values(
    files: &RepoFiles,
    doc: &Doc,
    recipe: Recipe<'_>,
    notes: &mut Vec<String>,
) -> Option<BTreeMap<String, Vec<String>>> {
    let Recipe {
        values,
        needs,
        templates,
    } = recipe;
    let mut read = BTreeMap::new();
    let mut nonempty = Vec::new();
    for (name, spec) in values {
        let r = read_value(files, Some(doc), spec, notes).ok()?;
        if r.read {
            nonempty.push(name.clone());
        }
        if let Some(items) = r.items {
            read.insert(name.clone(), items);
        }
    }
    if !needs.is_empty() && !needs.iter().any(|w| nonempty.contains(w)) {
        return None;
    }
    let all_read = templates
        .iter()
        .flat_map(|t| vars_of(t, &|n| values.contains_key(n)))
        .all(|v| read.contains_key(&v));
    all_read.then_some(read)
}

/// What a part gives; `None`: it does not apply.
fn read_part(
    p: &Part,
    files: &RepoFiles,
    notes: &mut Vec<String>,
) -> Option<Vec<(String, PatternSource)>> {
    if let Some(n) = &p.nearest {
        return nearest(n, &p.patterns, files);
    }
    let Some(from) = p.from.as_ref().filter(|f| !f.is_empty()) else {
        return Some(
            p.patterns
                .iter()
                .map(|g| (g.clone(), PatternSource::Default))
                .collect(),
        );
    };
    let doc = from.iter().find_map(|s| read_source(s, files, notes))?;
    for u in &p.unless {
        let mut scratch = Vec::new();
        let found = p.values.get(u).is_some_and(|spec| {
            read_value(files, Some(&doc), spec, &mut scratch).is_ok_and(|r| r.found)
        });
        if found {
            return None;
        }
    }
    let mut templates = p.patterns.clone();
    if let Some(each) = &p.each {
        templates.extend(each.files.iter().cloned());
    }
    let read = apply_values(
        files,
        &doc,
        Recipe {
            values: &p.values,
            needs: &p.needs,
            templates: &templates,
        },
        notes,
    )?;
    let Some(each) = &p.each else {
        let source = PatternSource::Config(doc.file.clone());
        return Some(
            p.patterns
                .iter()
                .flat_map(|t| fill(t, &read))
                .map(|g| (g, source.clone()))
                .collect(),
        );
    };
    let mut targets: Vec<String> = Vec::new();
    for entry in each.files.iter().flat_map(|t| fill(t, &read)) {
        if has_wildcard(&entry) {
            let Ok(glob) = Glob::new(&entry, Dialect::FILES) else {
                continue;
            };
            for f in files.paths() {
                if glob.is_match(f) && files.reaches(&entry, f) && !targets.contains(f) {
                    targets.push(f.clone());
                }
            }
        } else if !targets.contains(&entry) {
            targets.push(entry);
        }
    }
    if let Some(re) = &each.matches {
        let re = regex(re, notes)?;
        targets.retain(|f| re.is_match(f).unwrap_or(false));
    }
    let mut out = Vec::new();
    for f in targets {
        let Some(text) = files.text(&f) else { continue };
        let doc = Doc {
            file: f.clone(),
            value: Value::String(text.to_string()),
        };
        let recipe = Recipe {
            values: &each.values,
            needs: &each.needs,
            templates: &each.patterns,
        };
        if let Some(read) = apply_values(files, &doc, recipe, notes) {
            out.extend(
                each.patterns
                    .iter()
                    .flat_map(|t| fill(t, &read))
                    .map(|g| (g, PatternSource::Config(f.clone()))),
            );
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Each manifest whose key equals the value selects its directory, down to the manifests below it that do not
/// (excluded). Templates without `{dir}` are given once.
fn nearest(
    n: &Nearest,
    templates: &[String],
    files: &RepoFiles,
) -> Option<Vec<(String, PatternSource)>> {
    let suffix = format!("/{}", n.file);
    let manifests: Vec<&String> = files
        .paths()
        .iter()
        .filter(|f| {
            (**f == n.file || f.ends_with(&suffix))
                && !dirname(f)
                    .split('/')
                    .any(|seg| n.skip.iter().any(|s| s == seg))
        })
        .collect();
    let selected: BTreeSet<String> = manifests
        .iter()
        .filter(|f| {
            files
                .text(f)
                .and_then(|t| doc::parse(DataFormat::Jsonc, &t).ok())
                .and_then(|v| doc::navigate(&v, &n.json))
                .is_some_and(|v| v.as_str() == Some(n.equals.as_str()))
        })
        .map(|f| dirname(f).to_owned())
        .collect();
    if selected.is_empty() {
        return None;
    }
    let source = PatternSource::Config(n.file.clone());
    let is_dir = |t: &&String| !vars_of(t, &|v| v == "dir").is_empty();
    let with = |d: &str| BTreeMap::from([("dir".to_owned(), vec![d.to_owned()])]);
    let mut patterns: Vec<String> = templates.iter().filter(|t| !is_dir(t)).cloned().collect();
    for t in templates.iter().filter(is_dir) {
        for d in &selected {
            patterns.extend(fill(t, &with(d)));
        }
    }
    for t in templates.iter().filter(is_dir) {
        for f in &manifests {
            let d = dirname(f);
            if !selected.contains(d)
                && selected
                    .iter()
                    .any(|e| e.is_empty() || d.starts_with(&format!("{e}/")))
            {
                patterns.extend(fill(t, &with(d)).into_iter().map(|p| format!("!{p}")));
            }
        }
    }
    Some(patterns.into_iter().map(|g| (g, source.clone())).collect())
}

//! File roles' effective patterns (spec 03.43–03.52): each role's tool-config parts that apply (else its default
//! files), then the roles `part_of` it, then `forge.yaml`'s change. Computed once per command; every site reads
//! the same patterns.
//!
//! The parts are pack data (forge-packs `model::role_config`, typed at load); this module is their one interpreter.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_packs::ids::RoleName;
use forge_packs::model::project::RoleChange;
use forge_packs::model::role_config::{Invalid, Nearest, Part, PathBase, RoleValue, Source, Step};
use forge_packs::model::support::{Role, RoleAnchor, RoleMarker};

use forge_packs::model::values::{DataFormat, Polarity};
use forge_packs::{Catalog, ProjectConfig};
use serde_json::Value;

use crate::doc;
use crate::files::{RepoFiles, dirname};
use crate::units::Units;
use forge_core::glob::has_wildcard;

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

impl std::fmt::Display for PatternSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatternSource::Default => f.write_str("default"),
            PatternSource::Config(path) => f.write_str(path),
            PatternSource::PartOf(role) => write!(f, "part of {role}"),
            PatternSource::ProjectConfig => f.write_str("forge.yaml"),
        }
    }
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
    compiled: Glob,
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
        let within = if dir.is_empty() { path } else { &path[dir.len() + 1..] };
        let hit = |p: Polarity| {
            self.patterns.iter().any(|r| {
                r.polarity == p
                    && match r.anchor {
                        RoleAnchor::Repository => r.compiled.is_match(path) && files.reaches(&r.glob, path),
                        RoleAnchor::Unit if dir.is_empty() => r.compiled.is_match(path) && files.reaches(&r.glob, path),
                        RoleAnchor::Unit => {
                            r.compiled.is_match(within) && files.reaches(&format!("{dir}/{}", r.glob), path)
                        }
                    }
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
        self.roles.values().filter(move |r| r.markers.contains(&marker))
    }

    /// Whether a repository path is a file of some role carrying `marker`.
    pub fn is_marked(&self, files: &RepoFiles, units: &Units, marker: RoleMarker, path: &str) -> bool {
        self.marked(marker).any(|r| r.matches(files, units, path))
    }

    /// Computes every role (03.43, 03.48).
    pub(crate) fn compute(catalog: &Catalog, config: &ProjectConfig, files: &RepoFiles) -> Roles {
        // Each role's own patterns: its config parts that apply, else its files; or forge.yaml's `set`.
        let mut own: Own<'_> = BTreeMap::new();
        for role in catalog.roles() {
            let mut notes = Vec::new();
            let patterns = match config.roles.get(&role.name) {
                Some(RoleChange::Set(globs)) => globs.patterns().map(|g| (g, PatternSource::ProjectConfig)).collect(),
                _ => from_config(role, files, &mut notes)
                    .unwrap_or_else(|| role.files.patterns().map(|g| (g, PatternSource::Default)).collect()),
            };
            // A role's own globs are relative to the unit; read and project patterns are repository paths (03.62).
            let patterns = patterns
                .into_iter()
                .map(|(g, source)| {
                    let anchor = match source {
                        PatternSource::Default => RoleAnchor::Unit,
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
            let mut notes = own.get(&role.name).map(|(_, n)| n.clone()).unwrap_or_default();
            let mut seen = BTreeSet::new();
            let patterns = patterns
                .into_iter()
                .filter(|(g, _, anchor)| seen.insert((g.clone(), *anchor)))
                .filter_map(|(g, source, anchor)| {
                    let (polarity, glob) = match g.strip_prefix('!') {
                        Some(rest) => (Polarity::Exclude, rest.to_owned()),
                        None => (Polarity::Include, g),
                    };
                    // A pattern a tool's config gave may not compile: it is said under the role (03.47).
                    let compiled = Glob::new(&glob, Dialect::FILES).map_err(|e| notes.push(e.to_string())).ok()?;
                    Some(RolePattern { polarity, glob, anchor, source, compiled })
                })
                .collect();
            roles.insert(
                role.name.clone(),
                EffectiveRole { name: role.name.clone(), markers: role.markers.clone(), patterns, notes },
            );
        }
        Roles { roles }
    }
}

/// A role's own patterns, then those of each role part of it (by name), recursively. `part_of` is acyclic (03.45);
/// the stack only guards the walk.
fn gather(catalog: &Catalog, own: &Own<'_>, name: &RoleName, out: &mut Vec<Anchored>, stack: &mut Vec<RoleName>) {
    if stack.contains(name) {
        return;
    }
    let top = stack.is_empty();
    if let Some((patterns, _)) = own.get(name) {
        out.extend(patterns.iter().map(|(g, s, anchor)| {
            (g.clone(), if top { s.clone() } else { PatternSource::PartOf(name.clone()) }, *anchor)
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

/// A source as read: the file it was read from and its value.
struct Doc {
    file: String,
    value: Value,
}

/// A role's patterns from its config parts: the parts that apply, in order; `None` when none does.
fn from_config(role: &Role, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Vec<(String, PatternSource)>> {
    let mut out = Vec::new();
    let mut applied = false;
    for part in &role.config {
        match read_part(part, files, notes) {
            Some(parts) => {
                applied = true;
                out.extend(parts);
            }
            None if !part.otherwise.is_empty() => {
                applied = true;
                out.extend(part.otherwise.iter().map(|g| (g.clone(), PatternSource::Default)));
            }
            None => {}
        }
    }
    applied.then_some(out)
}

fn read_source(s: &Source, files: &RepoFiles) -> Option<Doc> {
    if let Some(path) = &s.exists {
        let prefix = format!("{}/", path.trim_end_matches('/'));
        let exists = files.contains(path) || files.paths().iter().any(|f| f.starts_with(&prefix));
        return exists.then(|| Doc { file: path.clone(), value: Value::String(path.clone()) });
    }
    let file = s.file.as_ref()?;
    let text = files.text(file)?;
    let parsed = s.format.unwrap_or(DataFormat::Text).parse(&text).ok()?;
    let found = match s.key.as_slice() {
        [] => Some(parsed),
        [k] => doc::navigate(&parsed, k),
        keys => {
            // The tables found, merged in order.
            let tables: Vec<serde_json::Map<String, Value>> =
                keys.iter().filter_map(|k| doc::navigate(&parsed, k)).filter_map(|v| v.as_object().cloned()).collect();
            (!tables.is_empty()).then(|| Value::Object(tables.into_iter().flatten().collect()))
        }
    };
    let value = match found {
        Some(v) => v,
        None if s.even_empty => Value::Object(serde_json::Map::new()),
        None => return None,
    };
    if s.is.is_some_and(|k| !doc::is_kind(&value, k)) {
        return None;
    }
    if s.steps.is_empty() {
        return Some(Doc { file: file.clone(), value });
    }
    let items: Vec<Value> =
        items(&value).into_iter().flat_map(|i| Step::run(&s.steps, i)).flatten().map(Value::String).collect();
    (!items.is_empty()).then(|| Doc { file: file.clone(), value: Value::Array(items) })
}

/// A value's items: a list's strings, else the value itself.
fn items(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        Value::Bool(_) | Value::Number(_) => vec![v.to_string()],
        _ => Vec::new(),
    }
}

/// An invalid item of a `fail` value: the part does not apply.
struct Failed;

/// A value's items as read from `doc` (before its default).
fn read_value(files: &RepoFiles, doc: &Doc, spec: &RoleValue, notes: &mut Vec<String>) -> Result<Vec<String>, Failed> {
    let own = spec.from.as_ref().map(|s| read_source(s, files));
    let Some(doc) = own.as_ref().map_or(Some(doc), Option::as_ref) else {
        return Ok(Vec::new());
    };
    let raw = match &spec.key {
        Some(k) => doc::navigate(&doc.value, k),
        None => Some(doc.value.clone()),
    };
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let mut kept = Vec::new();
    for item in items(&raw) {
        for x in Step::run(&spec.steps, item.clone()) {
            match x.and_then(|x| as_path(x, spec.path, doc)) {
                Some(x) if spec.nonempty && x.is_empty() => {}
                Some(x) => kept.push(x),
                None => {
                    if let Some(n) = &spec.note {
                        let raw = raw.to_string();
                        let vars = [("source", doc.file.as_str()), ("value", item.as_str()), ("raw", raw.as_str())];
                        notes.push(forge_core::template::fill(n, &vars));
                    }
                    if spec.invalid == Invalid::Fail {
                        return Err(Failed);
                    }
                }
            }
        }
    }
    Ok(kept)
}

/// An item as a repository path relative to `base`; `None`: it is not one (03.47). Without a base a value still
/// fills repository patterns (03.62): one that is absolute or leaves the repository is invalid.
fn as_path(x: String, base: Option<PathBase>, doc: &Doc) -> Option<String> {
    match base {
        Some(PathBase::Repo) => repo_path(&x, ""),
        Some(PathBase::File) => repo_path(&x, dirname(&doc.file)),
        None if x.is_empty() || repo_path(&x, "").is_some() => Some(x),
        None => None,
    }
}

/// A path from a config file, as a repository path (`./x/` → `x`); `None` when it is absolute or leaves the
/// repository (03.47).
fn repo_path(p: &str, base: &str) -> Option<String> {
    let s = p.trim().replace('\\', "/");
    let drive = s.len() > 1 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic();
    if s.is_empty() || s.starts_with('/') || drive {
        return None;
    }
    forge_core::relpath::normalize_rel(&format!("{base}/{s}"))
}

/// The `{name}`s of a template that `known` accepts, in order, each once.
fn vars_of(template: &str, known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in forge_core::template::placeholders(template) {
        if known(name) && !out.iter().any(|v| v == name) {
            out.push(name.to_owned());
        }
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
    let mut combos: Vec<Vec<(&str, &str)>> = vec![Vec::new()];
    for v in &vars {
        combos = combos
            .iter()
            .flat_map(|c| values[v].iter().map(|x| c.iter().copied().chain([(v.as_str(), x.as_str())]).collect()))
            .collect();
    }
    combos
        .into_iter()
        .map(|c| forge_core::template::fill(template, &c))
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
    values: &'a BTreeMap<String, RoleValue>,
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
    let Recipe { values, needs, templates } = recipe;
    let mut read = BTreeMap::new();
    let mut nonempty = Vec::new();
    for (name, spec) in values {
        let items = read_value(files, doc, spec, notes).ok()?;
        if !items.is_empty() {
            nonempty.push(name.clone());
            read.insert(name.clone(), items);
        } else if let Some(d) = &spec.default {
            read.insert(name.clone(), d.clone());
        }
    }
    if !needs.is_empty() && !needs.iter().any(|w| nonempty.contains(w)) {
        return None;
    }
    let all_read =
        templates.iter().flat_map(|t| vars_of(t, &|n| values.contains_key(n))).all(|v| read.contains_key(&v));
    all_read.then_some(read)
}

/// What a part gives; `None`: it does not apply.
fn read_part(p: &Part, files: &RepoFiles, notes: &mut Vec<String>) -> Option<Vec<(String, PatternSource)>> {
    if let Some(n) = &p.nearest {
        return nearest(n, &p.patterns, files);
    }
    if p.from.is_empty() {
        return Some(p.patterns.iter().map(|g| (g.clone(), PatternSource::Default)).collect());
    }
    let doc = p.from.iter().find_map(|s| read_source(s, files))?;
    let mut templates = p.patterns.clone();
    if let Some(each) = &p.each {
        templates.extend(each.files.iter().cloned());
    }
    let read = apply_values(files, &doc, Recipe { values: &p.values, needs: &p.needs, templates: &templates }, notes)?;
    let Some(each) = &p.each else {
        let source = PatternSource::Config(doc.file.clone());
        return Some(p.patterns.iter().flat_map(|t| fill(t, &read)).map(|g| (g, source.clone())).collect());
    };
    let mut targets: Vec<String> = Vec::new();
    for entry in each.files.iter().flat_map(|t| fill(t, &read)) {
        if has_wildcard(&entry) {
            let Ok(glob) = Glob::new(&entry, Dialect::FILES).map_err(|e| notes.push(e.to_string())) else {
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
        targets.retain(|f| re.is_match(f));
    }
    let mut out = Vec::new();
    for f in targets {
        let Some(text) = files.text(&f) else { continue };
        let doc = Doc { file: f.clone(), value: Value::String(text.to_string()) };
        let recipe = Recipe { values: &each.values, needs: &each.needs, templates: &each.patterns };
        if let Some(read) = apply_values(files, &doc, recipe, notes) {
            out.extend(
                each.patterns.iter().flat_map(|t| fill(t, &read)).map(|g| (g, PatternSource::Config(f.clone()))),
            );
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Each manifest whose key equals the value selects its directory, down to the manifests below it that do not
/// (excluded). Templates without `{dir}` are given once.
fn nearest(n: &Nearest, templates: &[String], files: &RepoFiles) -> Option<Vec<(String, PatternSource)>> {
    let suffix = format!("/{}", n.file);
    let manifests: Vec<&String> = files
        .paths()
        .iter()
        .filter(|f| {
            (**f == n.file || f.ends_with(&suffix)) && !dirname(f).split('/').any(|seg| n.skip.iter().any(|s| s == seg))
        })
        .collect();
    let selected: BTreeSet<String> = manifests
        .iter()
        .filter(|f| {
            files
                .text(f)
                .and_then(|t| n.format.parse(&t).ok())
                .and_then(|v| doc::navigate(&v, &n.key))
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
            if !selected.contains(d) && selected.iter().any(|e| e.is_empty() || d.starts_with(&format!("{e}/"))) {
                patterns.extend(fill(t, &with(d)).into_iter().map(|p| format!("!{p}")));
            }
        }
    }
    Some(patterns.into_iter().map(|g| (g, source.clone())).collect())
}

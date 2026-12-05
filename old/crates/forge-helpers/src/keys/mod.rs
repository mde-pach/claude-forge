//! Config-key assertions (§6.2 `keys`, §10.5): a rule names config files (a format, a place),
//! key paths and an operation, and the engine reports what the change broke.
//!
//! Two kinds of operation:
//! - **comparisons** (`no-new-entries`, `no-removed-entries`, `coverage-by-prefix`, `stays-on`,
//!   `stays-off`, `unchanged`, `no-loosen`) compare each changed file with its base copy; with
//!   `--all` there is no base, and nothing to compare;
//! - **requirements** (`at-least`, `version-at-least`, `contains-any`, `satisfies`,
//!   `same-major`, `in-set`) are asked of the tree as it is and as it was: what fails now and did not at
//!   the base is the change's, and so is what fails in a file the change created; with `--all`
//!   everything that fails.
//!
//! The engine knows formats, paths and operations only: which files, keys and values matter,
//! and what the agent reads, is the rule's.

pub mod doc;
pub use forge_packs::keys::path;

use std::collections::BTreeMap;

use forge_core::{Finding, Note, NoteKind};
use forge_packs::keys::{
    KeyAssertion, KeyIf, KeyOp, KeySet, KeysAbsent, KeysFile, KeysFormat, KeysPick, KeysTarget,
    Stricter,
};
use serde_json::{Map, Value};

use doc::{format_of, locate, number, parse, show, text, truthy};
use path::{Match, Path};

/// A place of settings: a `files` entry, or one of an adapter's config places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    pub format: Option<KeysFormat>,
    pub table: Option<String>,
    pub always: bool,
}

impl Place {
    pub fn of(f: &KeysFile) -> Place {
        Place {
            file: f.file.clone(),
            format: f.format,
            table: f.table.clone(),
            always: f.always,
        }
    }

    /// A path rather than a glob.
    pub fn literal(&self) -> bool {
        !self.file.contains(['*', '?', '[', '{'])
    }

    fn matches(&self, p: &str) -> bool {
        if self.literal() {
            return self.file == p;
        }
        globset::GlobBuilder::new(&self.file)
            .literal_separator(true)
            .build()
            .is_ok_and(|g| g.compile_matcher().is_match(p))
    }

    fn format(&self, path: &str) -> Option<KeysFormat> {
        self.format.or_else(|| format_of(path))
    }

    /// What `{table}` says: `tool.ruff.`, an INI file's `[pytest] `, or nothing.
    fn shown(&self, format: KeysFormat) -> String {
        match (&self.table, format) {
            (None, _) => String::new(),
            (Some(t), KeysFormat::Ini) => format!("[{t}] "),
            (Some(t), _) => format!("{t}."),
        }
    }
}

/// The files the assertions read.
pub trait Tree {
    /// A file as it is now (None: absent).
    fn now(&self, path: &str) -> Option<String>;
    /// A file at the change's base: a changed file's base copy (None: the change created it),
    /// any other as it is now.
    fn base(&self, path: &str) -> Option<String>;
    /// The changed files.
    fn changed(&self) -> &[String];
    /// The whole project, with no base (`--all`).
    fn all(&self) -> bool;
    /// Every file of the project (`--all`).
    fn files(&self) -> Vec<String>;

    /// The workspace packages' directories (§5.3), relative to the root.
    fn workspaces(&self) -> Vec<String> {
        Vec::new()
    }

    fn is_changed(&self, path: &str) -> bool {
        self.changed().iter().any(|c| c == path)
    }

    /// The change created it.
    fn created(&self, path: &str) -> bool {
        !self.all() && self.is_changed(path) && self.base(path).is_none()
    }
}

/// What a keys check knows: the tree, the rule, Forge's cooldown.
pub struct Run<'a> {
    pub tree: &'a dyn Tree,
    pub rule: &'a str,
    /// Forge's release cooldown, in seconds (`at_least: cooldown`).
    pub cooldown: u64,
}

/// A keys check's findings, and what kept it from checking.
#[derive(Debug, Default)]
pub struct Outcome {
    pub findings: Vec<Finding>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Now,
    Base,
}

/// A file read on one side.
#[derive(Debug, Clone)]
struct Loaded {
    path: String,
    format: KeysFormat,
    /// What `{table}` says.
    table: String,
    text: Option<String>,
    /// The settings (its table; Null when the table is absent); None: the file is absent or
    /// does not parse.
    doc: Option<Value>,
    error: Option<String>,
}

fn load(tree: &dyn Tree, side: Side, path: &str, place: &Place) -> Loaded {
    let format = place.format(path).unwrap_or(KeysFormat::Text);
    let text = match side {
        Side::Now => tree.now(path),
        Side::Base => tree.base(path),
    };
    let (doc, error) = match text.as_deref().map(|t| parse(format, t)) {
        None => (None, None),
        Some(Ok(v)) => (
            Some(
                doc::table(&v, format, place.table.as_deref())
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            None,
        ),
        Some(Err(e)) => (None, Some(e)),
    };
    Loaded {
        path: path.to_owned(),
        format,
        table: place.shown(format),
        text,
        doc,
        error,
    }
}

/// Whether a file holds a place for `pick: first`: it is there, and has its table or `always`.
fn holds(l: &Loaded, place: &Place) -> bool {
    l.text.is_some()
        && (place.always || place.table.is_none() || l.doc.as_ref().is_some_and(|d| !d.is_null()))
}

/// The keys target's findings on the tree.
pub fn check(t: &KeysTarget, places: &[Place], run: &Run<'_>) -> Outcome {
    let mut out = Outcome::default();
    let mut e = Eval {
        t,
        run,
        out: &mut out,
        broken: Vec::new(),
    };
    e.target(places);
    out
}

struct Eval<'a, 'o> {
    t: &'a KeysTarget,
    run: &'a Run<'a>,
    out: &'o mut Outcome,
    /// Files already said not to parse.
    broken: Vec<String>,
}

/// One finding before it is written: where, and what the message's placeholders hold.
#[derive(Debug, Clone, Default)]
struct Hit {
    vars: BTreeMap<String, String>,
    caps: Vec<String>,
    entry: Option<Value>,
    /// Names to find its line by, most precise first: (name, a list item).
    at: Vec<(String, bool)>,
}

impl Hit {
    fn of(m: &Match, l: &Loaded) -> Hit {
        let mut h = Hit {
            caps: m.caps.clone(),
            ..Hit::default()
        };
        h.vars
            .insert("key".into(), format!("{}{}", l.table, m.keys.join(".")));
        h.at = m.keys.iter().rev().map(|k| (k.clone(), false)).collect();
        h
    }

    fn var(mut self, k: &str, v: impl Into<String>) -> Hit {
        self.vars.insert(k.into(), v.into());
        self
    }

    fn entry(mut self, shown: &str, v: &Value) -> Hit {
        self.vars.insert("entry".into(), shown.to_owned());
        self.entry = Some(v.clone());
        self.at.insert(0, (shown.to_owned(), true));
        self.at.insert(1, (shown.to_owned(), false));
        self
    }
}

impl Eval<'_, '_> {
    fn target(&mut self, places: &[Place]) {
        let tree = self.run.tree;
        let files = self.files(places);
        for (ai, a) in self.t.assert.iter().enumerate() {
            let own;
            let files: &[(String, Place)] = match &a.file {
                Some(f) => {
                    own = vec![(
                        f.clone(),
                        Place {
                            file: f.clone(),
                            format: a.format,
                            table: None,
                            always: true,
                        },
                    )];
                    &own
                }
                None => &files,
            };
            if a.op.compares() {
                if !tree.all() {
                    self.compare(a, files);
                }
            } else {
                self.require(ai, a, files);
            }
        }
    }

    /// The files the target reads: with `pick: first`, the place that holds now (each side
    /// picks its own when asserting); else every literal place, and the changed (with `--all`,
    /// every) files a place matches.
    fn files(&self, places: &[Place]) -> Vec<(String, Place)> {
        let tree = self.run.tree;
        let mut out: Vec<(String, Place)> = Vec::new();
        if self.t.pick == KeysPick::First {
            for p in places {
                out.push((p.file.clone(), p.clone()));
            }
            return out;
        }
        // a file may hold several places (pyproject.toml's tables)
        let mut push = |f: &str, p: &Place| {
            if !out.iter().any(|(g, q)| g == f && q == p) {
                out.push((f.to_owned(), p.clone()));
            }
        };
        for p in places.iter().filter(|p| p.literal()) {
            push(&p.file, p);
        }
        let candidates = if tree.all() {
            tree.files()
        } else {
            tree.changed().to_vec()
        };
        for c in candidates {
            for p in places.iter().filter(|p| !p.literal() && p.matches(&c)) {
                push(&c, p);
            }
        }
        out
    }

    /// The file `pick: first` reads on a side.
    fn picked(&self, files: &[(String, Place)], side: Side) -> Option<Loaded> {
        files.iter().find_map(|(f, p)| {
            let l = load(self.run.tree, side, f, p);
            holds(&l, p).then_some(l)
        })
    }

    fn unparsed(&mut self, l: &Loaded) {
        let Some(e) = &l.error else { return };
        if self.broken.contains(&l.path) {
            return;
        }
        self.broken.push(l.path.clone());
        let first = e.lines().next().unwrap_or(e);
        self.out.findings.push(
            Finding::error(self.run.rule, format!("cannot be parsed ({first})"))
                .at(l.path.as_str(), None),
        );
    }

    fn finding(&self, a: &KeyAssertion, l: &Loaded, h: &Hit) -> Finding {
        let mut vars = h.vars.clone();
        vars.entry("file".into()).or_insert_with(|| l.path.clone());
        vars.entry("table".into())
            .or_insert_with(|| l.table.clone());
        let msg = render(&a.says, &vars, &h.caps, h.entry.as_ref());
        let line = l.text.as_deref().and_then(|t| {
            h.at.iter()
                .find_map(|(n, item)| locate(t, l.format, n, *item))
        });
        Finding::error(self.run.rule, msg).at(l.path.as_str(), line)
    }

    // ------------------------------------------------------------ comparisons

    fn compare(&mut self, a: &KeyAssertion, files: &[(String, Place)]) {
        let tree = self.run.tree;
        let pairs: Vec<(Loaded, Loaded)> = if self.t.pick == KeysPick::First {
            match (
                self.picked(files, Side::Base),
                self.picked(files, Side::Now),
            ) {
                (Some(b), Some(n)) if tree.is_changed(&n.path) => vec![(b, n)],
                _ => vec![],
            }
        } else {
            files
                .iter()
                .filter(|(f, _)| tree.is_changed(f))
                .map(|(f, p)| (load(tree, Side::Base, f, p), load(tree, Side::Now, f, p)))
                .collect()
        };
        let empty = self.t.absent == Some(KeysAbsent::Empty);
        let mut removed: Vec<(usize, Finding, String)> = Vec::new();
        let mut added: Vec<(usize, String)> = Vec::new();
        for (fi, (mut b, mut n)) in pairs.into_iter().enumerate() {
            if b.error.is_some() {
                continue;
            }
            if n.error.is_some() {
                self.unparsed(&n);
                continue;
            }
            for l in [&mut b, &mut n] {
                if l.text.is_none() {
                    if !empty {
                        break;
                    }
                    l.doc = Some(Value::Object(Map::new()));
                }
            }
            let (Some(bd), Some(nd)) = (b.doc.clone(), n.doc.clone()) else {
                continue;
            };
            let hits = match a.op {
                KeyOp::NoNewEntries => entries_hits(a, &bd, &nd, &n, true),
                KeyOp::NoRemovedEntries => {
                    for e in entries_hits(a, &bd, &nd, &n, true) {
                        added.push((fi, e.vars.get("entry").cloned().unwrap_or_default()));
                    }
                    let hits = entries_hits(a, &nd, &bd, &b, false);
                    for h in hits {
                        let entry = h.vars.get("entry").cloned().unwrap_or_default();
                        // what was removed is said about the file as it is
                        let mut f = self.finding(a, &b, &h);
                        f.line = None;
                        removed.push((fi, f, entry));
                    }
                    continue;
                }
                KeyOp::CoverageByPrefix => coverage(a, &bd, &nd, &b),
                KeyOp::StaysOn => switched(a, &bd, &nd, &b, &n, false),
                KeyOp::StaysOff => switched(a, &bd, &nd, &b, &n, true),
                KeyOp::Unchanged => unchanged(a, &bd, &nd, &b, &n),
                KeyOp::NoLoosen => loosened(a, &bd, &nd, &b, &n),
                _ => Vec::new(),
            };
            for h in hits {
                let f = self.finding(a, &n, &h);
                self.out.findings.push(f);
            }
        }
        // an entry moved to another file of the target is not removed
        for (fi, f, entry) in removed {
            if let Some(i) = added.iter().position(|(g, e)| *g != fi && *e == entry) {
                added.remove(i);
                continue;
            }
            self.out.findings.push(f);
        }
    }

    // ------------------------------------------------------------ requirements

    fn require(&mut self, ai: usize, a: &KeyAssertion, files: &[(String, Place)]) {
        let tree = self.run.tree;
        let first = self.t.pick == KeysPick::First && a.file.is_none();
        let fails_now = self.fails(a, files, Side::Now, first);
        let fails_base = if tree.all() {
            Vec::new()
        } else {
            self.fails(a, files, Side::Base, first)
        };
        let key = |f: &(String, String, Finding, Loaded)| {
            format!("{ai}\0{}\0{}", if first { "" } else { &f.0 }, f.1)
        };
        let before: Vec<String> = fails_base.iter().map(key).collect();
        for f in &fails_now {
            let placed = f.2.path.as_deref().unwrap_or("");
            if tree.all() || tree.created(placed) || !before.contains(&key(f)) {
                self.out.findings.push(f.2.clone());
            }
        }
    }

    /// What fails on a side: (file, what, the finding, the file).
    fn fails(
        &mut self,
        a: &KeyAssertion,
        files: &[(String, Place)],
        side: Side,
        first: bool,
    ) -> Vec<(String, String, Finding, Loaded)> {
        let tree = self.run.tree;
        let loaded: Vec<Loaded> = if first {
            self.picked(files, side).into_iter().collect()
        } else {
            files.iter().map(|(f, p)| load(tree, side, f, p)).collect()
        };
        let mut out = Vec::new();
        for l in loaded {
            if l.error.is_some() {
                if side == Side::Now && tree.base(&l.path) != l.text {
                    self.unparsed(&l);
                }
                continue;
            }
            // an absent file has none of its settings
            let doc = l.doc.clone().unwrap_or(Value::Null);
            if let Some(c) = &a.if_
                && !has_any(c, &doc)
            {
                continue;
            }
            let hits: Vec<Failing> = match a.op {
                KeyOp::AtLeast => at_least(a, &doc, &l, self.run.cooldown),
                KeyOp::VersionAtLeast => version_at_least(a, &doc, &l),
                KeyOp::ContainsAny => contains_any(a, &doc, &l),
                KeyOp::Satisfies => {
                    if l.text.is_none() {
                        continue;
                    }
                    satisfies(a, &doc, &l, tree, side)
                }
                KeyOp::InSet => in_set(a, &doc, &l, tree, side),
                KeyOp::SameMajor => {
                    let (h, notes) = same_major(a, &doc, &l, self.run.rule);
                    if side == Side::Now {
                        self.out.notes.extend(notes);
                    }
                    h
                }
                _ => Vec::new(),
            };
            for (what, h, other) in hits {
                // a finding about two files is placed in the one the change touched
                let placed = match other {
                    Some(o) if !tree.is_changed(&l.path) && tree.is_changed(&o) => {
                        let ol = load(
                            tree,
                            side,
                            &o,
                            &Place {
                                file: o.clone(),
                                format: a.of.as_ref().and_then(|r| r.format),
                                table: None,
                                always: true,
                            },
                        );
                        let mut f = self.finding(a, &l, &h);
                        f.path = Some(ol.path.clone());
                        f.line = None;
                        f
                    }
                    _ => self.finding(a, &l, &h),
                };
                out.push((l.path.clone(), what, placed, l.clone()));
            }
        }
        out
    }
}

// ---------------------------------------------------------------- the assertion's paths

fn paths(keys: &[String]) -> Vec<Path> {
    keys.iter().filter_map(|k| Path::parse(k).ok()).collect()
}

/// Every match of the assertion's paths in `doc`, with its path's index.
fn all_matches(ps: &[Path], doc: &Value) -> Vec<(usize, Match)> {
    ps.iter()
        .enumerate()
        .flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m)))
        .collect()
}

/// A value read at the assertion's `object_key` when it is a map that has it.
fn read<'v>(a: &KeyAssertion, v: &'v Value) -> &'v Value {
    match (&a.object_key, v) {
        (Some(k), Value::Object(o)) => o.get(k).unwrap_or(v),
        _ => v,
    }
}

/// Matches of both sides paired by path and wildcards: (base, now), base's first.
type Pair = (Option<Match>, Option<Match>);

fn pairs(a: &KeyAssertion, b: &Value, n: &Value) -> Vec<(usize, Pair)> {
    let ps = paths(a.key.as_slice());
    let mut out: Vec<(usize, Vec<String>, Pair)> = Vec::new();
    for (i, m) in all_matches(&ps, b) {
        out.push((i, m.caps.clone(), (Some(m), None)));
    }
    for (i, m) in all_matches(&ps, n) {
        match out
            .iter_mut()
            .find(|(j, c, p)| *j == i && *c == m.caps && p.1.is_none())
        {
            Some(x) => x.2.1 = Some(m),
            None => out.push((i, m.caps.clone(), (None, Some(m)))),
        }
    }
    out.into_iter().map(|(i, _, p)| (i, p)).collect()
}

/// Whether the document's key has one of `any` (`if`).
fn has_any(c: &KeyIf, doc: &Value) -> bool {
    let Ok(p) = Path::parse(&c.key) else {
        return false;
    };
    p.matches(doc).iter().any(|m| {
        let items: Vec<String> = match &m.value {
            Value::Array(a) => a.iter().map(text).collect(),
            Value::Object(o) => o.keys().cloned().collect(),
            v => vec![text(v)],
        };
        items.iter().any(|i| c.any.contains(i))
    })
}

// ---------------------------------------------------------------- entries

/// An entry: what it is compared as, what the agent reads, its value.
struct Entry {
    key: String,
    shown: String,
    value: Value,
}

fn re(p: &str) -> Option<regex::Regex> {
    // ASCII word boundaries where the pattern allows it, as JavaScript reads `\b`
    regex::Regex::new(&format!("(?-u:{p})"))
        .or_else(|_| regex::Regex::new(p))
        .ok()
}

fn words(s: &str, value_flags: &[String]) -> Vec<String> {
    let w: Vec<&str> = s.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if value_flags.iter().any(|f| f == w[i]) && i + 1 < w.len() {
            out.push(format!("{} {}", w[i], w[i + 1]));
            i += 2;
        } else {
            out.push(w[i].to_owned());
            i += 1;
        }
    }
    out
}

fn entries(a: &KeyAssertion, v: Option<&Value>) -> Vec<Entry> {
    let Some(v) = v else { return Vec::new() };
    let mut raw: Vec<(String, Value)> = Vec::new();
    if !a.patterns.is_empty() {
        let s = text(v);
        for p in &a.patterns {
            let Some(r) = re(p) else { continue };
            for c in r.captures_iter(&s) {
                let m = c.get(1).or_else(|| c.get(0)).map_or("", |m| m.as_str());
                raw.push((m.trim().to_owned(), Value::String(m.trim().to_owned())));
            }
        }
    } else {
        let split = |s: &str| -> Vec<String> {
            match a.split.as_deref() {
                None => vec![s.to_owned()],
                Some("words") => words(s, &a.value_flags),
                Some("lines") => s
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect(),
                Some(sep) => s
                    .split(sep)
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect(),
            }
        };
        match v {
            Value::Null => {}
            Value::Array(items) => {
                for i in items {
                    match i {
                        Value::String(s) => {
                            raw.extend(split(s).into_iter().map(|x| (x.clone(), Value::String(x))))
                        }
                        Value::Object(_) | Value::Array(_) => raw.push((i.to_string(), i.clone())),
                        other => raw.push((text(other), other.clone())),
                    }
                }
            }
            Value::Object(o) => {
                raw.extend(o.keys().map(|k| (k.clone(), Value::String(k.clone()))));
            }
            Value::String(s) => {
                raw.extend(split(s).into_iter().map(|x| (x.clone(), Value::String(x))));
            }
            other => raw.push((text(other), other.clone())),
        }
    }
    // with a group, the entry is what `matching` captured; else the whole entry
    if let Some(r) = a.matching.as_deref().and_then(re) {
        raw = raw
            .into_iter()
            .filter_map(|(s, v)| {
                let c = r.captures(&s)?;
                Some(match c.get(1) {
                    Some(m) => (m.as_str().to_owned(), Value::String(m.as_str().to_owned())),
                    None => (s, v),
                })
            })
            .collect();
    }
    if let Some(sep) = &a.each {
        raw = raw
            .into_iter()
            .flat_map(|(s, v)| {
                if v.is_string() {
                    s.split(sep.as_str())
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(|x| (x.to_owned(), Value::String(x.to_owned())))
                        .collect::<Vec<_>>()
                } else {
                    vec![(s, v)]
                }
            })
            .collect();
    }
    // a value the allowlist holds is not an entry the comparisons count
    if let Some(r) = a.allowed.as_deref().and_then(re) {
        raw.retain(|(s, _)| !r.is_match(s));
    }
    let mut out: Vec<Entry> = Vec::new();
    for (s, v) in raw {
        let s = if a.ignore_space {
            s.replace(' ', "")
        } else {
            s
        };
        let shown = if v.is_object() {
            "{…}".to_owned()
        } else {
            s.clone()
        };
        if !out.iter().any(|e| e.key == s) {
            out.push(Entry {
                key: s,
                shown,
                value: v,
            });
        }
    }
    out
}

/// Whether the assertion compares matches (a path ending in a wildcard, nothing splitting
/// their values) rather than the entries of values.
fn by_match(a: &KeyAssertion, p: &Path) -> bool {
    p.ends_wild()
        && a.patterns.is_empty()
        && a.split.is_none()
        && a.matching.is_none()
        && a.each.is_none()
}

/// The entries `to` has and `from` has not (`no-new-entries` from base to now; reversed,
/// what was removed). `l` is the file the hits are said about.
fn entries_hits(a: &KeyAssertion, from: &Value, to: &Value, l: &Loaded, new: bool) -> Vec<Hit> {
    if let Some(c) = &a.if_
        && !has_any(c, to)
    {
        return Vec::new();
    }
    let ps = paths(a.key.as_slice());
    // `by` on a new entry: only what the base's selection covered counts
    let selected: Option<Vec<String>> = (new && a.op == KeyOp::NoNewEntries)
        .then_some(a.by.as_ref())
        .flatten()
        .map(|by| {
            let set: Vec<String> = all_matches(&paths(by.as_slice()), from)
                .iter()
                .flat_map(|(_, m)| entries(a, Some(&m.value)))
                .map(|e| e.key)
                .collect();
            if set.is_empty() {
                a.by_default.clone()
            } else {
                set
            }
        });
    let counts = |entry: &str| {
        selected.as_ref().is_none_or(|sel| {
            sel.iter()
                .any(|s| a.all.as_deref() == Some(s.as_str()) || entry.starts_with(s.as_str()))
        })
    };
    let mut out = Vec::new();
    let (bm, nm) = (all_matches(&ps, from), all_matches(&ps, to));
    for (i, m) in &nm {
        let had = bm.iter().find(|(j, x)| j == i && x.caps == m.caps);
        if by_match(a, &ps[*i]) {
            if had.is_some() {
                continue;
            }
            if !counts(&text(read(a, &m.value))) && !counts(m.caps.last().map_or("", |c| c)) {
                continue;
            }
            if new
                && let Some(vm) = a.values_matching.as_deref().and_then(re)
                && !vm.is_match(&text(read(a, &m.value)))
            {
                continue;
            }
            let entry = m.caps.last().cloned().unwrap_or_default();
            let h = Hit::of(m, l)
                .entry(&entry, &m.value)
                .var("before", show(had.map(|x| read(a, &x.1.value))))
                .var("after", show(Some(read(a, &m.value))));
            let h = if new {
                h
            } else {
                // what was removed: its value at the base
                h.var("before", show(Some(read(a, &m.value))))
            };
            out.push(h);
            continue;
        }
        let had: Vec<Entry> = entries(a, had.map(|x| &x.1.value));
        for e in entries(a, Some(&m.value)) {
            if !had.iter().any(|h| h.key == e.key) && counts(&e.key) {
                out.push(Hit::of(m, l).entry(&e.shown, &e.value));
            }
        }
    }
    out
}

fn coverage(a: &KeyAssertion, b: &Value, n: &Value, l: &Loaded) -> Vec<Hit> {
    if let Some(c) = &a.if_
        && !has_any(c, b)
    {
        return Vec::new();
    }
    let by = paths(a.by.as_ref().unwrap_or(&a.key).as_slice());
    let now: Vec<Entry> = all_matches(&by, n)
        .iter()
        .flat_map(|(_, m)| entries(a, Some(&m.value)))
        .collect();
    let covered = |e: &str| {
        now.iter()
            .any(|s| a.all.as_deref() == Some(s.key.as_str()) || e.starts_with(s.key.as_str()))
    };
    let mut out = Vec::new();
    for (_, m) in all_matches(&paths(a.key.as_slice()), b) {
        for e in entries(a, Some(&m.value)) {
            if !covered(&e.key) {
                out.push(Hit::of(&m, l).entry(&e.shown, &e.value));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- values

/// Whether a value is on: equal to `value`, set to anything but `unless`, or true.
fn on(a: &KeyAssertion, v: Option<&Value>) -> bool {
    let Some(v) = v.map(|v| read(a, v)) else {
        return false;
    };
    if v.is_null() {
        return false;
    }
    if let Some(want) = &a.value {
        return text(v).eq_ignore_ascii_case(&text(want));
    }
    if let Some(off) = &a.unless {
        return !text(v).eq_ignore_ascii_case(&text(off));
    }
    truthy(v)
}

/// `stays-on` (`off` false) and `stays-off` (`off` true).
fn switched(
    a: &KeyAssertion,
    b: &Value,
    n: &Value,
    bl: &Loaded,
    nl: &Loaded,
    off: bool,
) -> Vec<Hit> {
    let side = if off { n } else { b };
    if let Some(c) = &a.if_
        && !has_any(c, side)
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (_, (bm, nm)) in pairs(a, b, n) {
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        let hit = if off {
            on(a, vn) && !on(a, vb)
        } else {
            on(a, vb) && !on(a, vn)
        };
        if !hit {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(
            h.var("before", show(vb.map(|v| read(a, v))))
                .var("after", show(vn.map(|v| read(a, v)))),
        );
    }
    out
}

fn unchanged(a: &KeyAssertion, b: &Value, n: &Value, bl: &Loaded, nl: &Loaded) -> Vec<Hit> {
    let ps = paths(a.key.as_slice());
    let wild = ps.iter().any(Path::ends_wild);
    let mut out = Vec::new();
    let pairs = pairs(a, b, n);
    if pairs.is_empty() && !wild {
        return out;
    }
    for (_, (bm, nm)) in pairs {
        // over a wildcard, what was removed is not a change of a value
        if wild && nm.is_none() {
            continue;
        }
        let (vb, vn) = (bm.as_ref().map(|m| &m.value), nm.as_ref().map(|m| &m.value));
        if vb == vn {
            continue;
        }
        let h = match (&nm, &bm) {
            (Some(m), _) => Hit::of(m, nl),
            (None, Some(m)) => Hit::of(m, bl),
            _ => continue,
        };
        out.push(h.var("before", show(vb)).var("after", show(vn)));
    }
    out
}

/// A value's rank on the assertion's levels (or its number).
fn rank(a: &KeyAssertion, v: &Value) -> Option<f64> {
    if a.stricter.is_some() {
        return number(v);
    }
    let t = text(v);
    a.levels
        .iter()
        .position(|l| l.as_slice().contains(&t))
        .map(|i| i as f64)
}

fn loosened(a: &KeyAssertion, b: &Value, n: &Value, bl: &Loaded, nl: &Loaded) -> Vec<Hit> {
    let mut out = Vec::new();
    let unset = match a.unset.as_deref() {
        Some("ignore") => None,
        Some(level) => rank(a, &Value::String(level.to_owned())),
        None => Some(0.0),
    };
    for (_, (bm, nm)) in pairs(a, b, n) {
        let vb = bm.as_ref().map(|m| read(a, &m.value).clone());
        let vn = match (&nm, &bm) {
            (Some(m), _) => Some(read(a, &m.value).clone()),
            (None, Some(m)) if a.inherit => {
                path::inherited(n, &m.keys).map(|v| read(a, &v).clone())
            }
            _ => None,
        };
        let lowered = match a.stricter {
            Some(Stricter::Higher) => {
                let Some(x) = vb.as_ref().and_then(number) else {
                    continue;
                };
                vn.as_ref().and_then(number).is_none_or(|y| y < x)
            }
            Some(Stricter::Lower) => {
                let Some(x) = vb.as_ref().and_then(number).filter(|x| *x > 0.0) else {
                    continue;
                };
                vn.as_ref()
                    .and_then(number)
                    .is_none_or(|y| y <= 0.0 || y > x)
            }
            None => {
                let rb = match &vb {
                    Some(v) => rank(a, v),
                    None => unset,
                };
                let rn = match &vn {
                    Some(v) => rank(a, v),
                    None => unset,
                };
                matches!((rb, rn), (Some(x), Some(y)) if y < x)
            }
        };
        if !lowered {
            continue;
        }
        let h = match (&bm, &nm) {
            (Some(m), _) => Hit::of(m, bl),
            (None, Some(m)) => Hit::of(m, nl),
            _ => continue,
        };
        out.push(
            h.var("before", show(vb.as_ref()))
                .var("after", show(vn.as_ref())),
        );
    }
    out
}

// ---------------------------------------------------------------- requirements

/// What a requirement found failing: what it is about (for the base to have it too), the hit,
/// and the other file it read (a finding about two files is placed in the one changed).
type Failing = (String, Hit, Option<String>);

/// "3 days", "36 hours", "90 seconds".
pub fn duration_words(secs: u64) -> String {
    let plural = |n: u64, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    if secs % 86_400 == 0 {
        plural(secs / 86_400, "day")
    } else if secs % 3600 == 0 {
        plural(secs / 3600, "hour")
    } else {
        plural(secs, "second")
    }
}

pub use forge_packs::keys::duration_seconds;

fn at_least(a: &KeyAssertion, doc: &Value, l: &Loaded, cooldown: u64) -> Vec<Failing> {
    let want_secs = match a.at_least.as_deref() {
        Some("cooldown") | None => cooldown,
        Some(d) => duration_seconds(d).map_or(cooldown, |s| s as u64),
    };
    let ps = paths(a.key.as_slice());
    let m = all_matches(&ps, doc).into_iter().next();
    let value = m.as_ref().map(|(_, m)| m.value.clone());
    let secs = value.as_ref().and_then(|v| {
        let unit = a.unit.map(|u| u.seconds() as f64);
        match v {
            Value::Number(n) => n.as_f64().and_then(|n| unit.map(|u| n * u)),
            Value::String(s) => match s.trim().parse::<f64>() {
                Ok(n) => unit.map(|u| n * u),
                Err(_) if a.durations => duration_seconds(s),
                Err(_) => None,
            },
            _ => None,
        }
    });
    let (ok, want, duration) = match a.unit {
        Some(u) => {
            let per = u.seconds();
            let want = want_secs.div_ceil(per).max(1);
            let ok = secs.is_some_and(|s| s / per as f64 >= want as f64);
            (ok, want.to_string(), duration_words(want * per))
        }
        None => (
            secs.is_some_and(|s| s >= want_secs as f64),
            duration_words(want_secs),
            duration_words(want_secs),
        ),
    };
    if ok {
        return Vec::new();
    }
    let key = a.key.as_slice()[0]
        .split('|')
        .next()
        .unwrap_or("")
        .to_owned();
    let mut h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => {
            let mut h = Hit::default();
            h.vars.insert("key".into(), format!("{}{key}", l.table));
            h.at = vec![(key.rsplit('.').next().unwrap_or(&key).to_owned(), false)];
            h
        }
    };
    h = h
        .var("value", show(value.as_ref()))
        .var("want", want)
        .var("duration", duration);
    vec![(key, h, None)]
}

/// The lowest version a range allows (`>=11.10`, `^4.1.0`, `11.12.0`), or None.
pub fn lowest(range: &str) -> Option<String> {
    let re = regex::Regex::new(r"^(?:>=|\^|~|=|v)?\s*(\d+(?:\.\d+){0,2})(?:[-+]\S*)?(?:\s|$)")
        .expect("regex");
    let mut low: Option<String> = None;
    for r in range.split("||").map(str::trim) {
        let v = re.captures(r)?[1].to_owned();
        if low.as_deref().is_none_or(|l| !version_ge(&v, l)) {
            low = Some(v);
        }
    }
    low
}

/// a >= b, on their first three numbers.
pub fn version_ge(a: &str, b: &str) -> bool {
    forge_packs::version::compare(a, b) != std::cmp::Ordering::Less
}

fn version_at_least(a: &KeyAssertion, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let first = a.version.as_deref().unwrap_or("0");
    let pattern = a.pattern.as_deref().and_then(|p| regex::Regex::new(p).ok());
    let ps = paths(a.key.as_slice());
    let matches = all_matches(&ps, doc);
    let mut values: Vec<String> = Vec::new();
    let mut at: Vec<(String, bool)> = Vec::new();
    for (_, m) in &matches {
        let t = text(&m.value);
        let v = match &pattern {
            Some(p) => match p.captures(&t) {
                Some(c) => c
                    .get(1)
                    .or_else(|| c.get(0))
                    .map_or(t.clone(), |x| x.as_str().trim().to_owned()),
                None => continue,
            },
            None => t,
        };
        at.extend(m.keys.iter().rev().map(|k| (k.clone(), false)));
        values.push(v);
    }
    let pins = if a.required {
        let old = values
            .iter()
            .any(|v| lowest(v).is_none_or(|lo| !version_ge(&lo, first)));
        (values.is_empty() || old).then(|| {
            if values.is_empty() {
                "nothing".to_owned()
            } else {
                values.join(", ")
            }
        })
    } else {
        let old: Vec<&String> = values
            .iter()
            .filter(|v| lowest(v).is_some_and(|lo| !version_ge(&lo, first)))
            .collect();
        (!old.is_empty()).then(|| {
            old.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
    };
    let Some(pins) = pins else { return Vec::new() };
    let key = a.key.as_slice()[0]
        .split('|')
        .next()
        .unwrap_or("")
        .to_owned();
    let mut h = Hit::default()
        .var("key", format!("{}{key}", l.table))
        .var("pins", pins)
        .var(
            "value",
            if values.is_empty() {
                "unset".to_owned()
            } else {
                values.join(", ")
            },
        )
        .var("want", first);
    if at.is_empty() {
        at.push((key.rsplit('.').next().unwrap_or(&key).to_owned(), false));
    }
    h.at = at;
    vec![(String::new(), h, None)]
}

fn contains_any(a: &KeyAssertion, doc: &Value, l: &Loaded) -> Vec<Failing> {
    let ps = paths(a.key.as_slice());
    let m = all_matches(&ps, doc).into_iter().next();
    let have = entries(a, m.as_ref().map(|(_, m)| &m.value));
    let norm = |s: &str| {
        if a.ignore_space {
            s.replace(' ', "")
        } else {
            s.to_owned()
        }
    };
    if have
        .iter()
        .any(|e| a.values.iter().any(|v| norm(v) == e.key))
    {
        return Vec::new();
    }
    let key = a.key.as_slice()[0]
        .split('|')
        .next()
        .unwrap_or("")
        .to_owned();
    let h = match &m {
        Some((_, m)) => Hit::of(m, l),
        None => Hit::default().var("key", format!("{}{key}", l.table)),
    };
    vec![(key, h, None)]
}

/// The names of an `in-set` set on a side, each with what `{set}` says for it: its sources in
/// order, the first giving a name winning.
fn set_names(set: &KeySet, tree: &dyn Tree, side: Side) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let files: Vec<String> = if set.workspaces {
        tree.workspaces()
            .iter()
            .map(|d| format!("{d}/{}", set.file))
            .collect()
    } else {
        vec![set.file.clone()]
    };
    for f in files {
        let raw = match side {
            Side::Now => tree.now(&f),
            Side::Base => tree.base(&f),
        };
        let Some(format) = set.format.or_else(|| format_of(&f)) else {
            continue;
        };
        let Some(doc) = raw.and_then(|t| parse(format, &t).ok()) else {
            continue;
        };
        if set.unless.as_ref().is_some_and(|c| has_any(c, &doc)) {
            continue;
        }
        for k in &set.keys {
            let Ok(p) = Path::parse(&k.key) else { continue };
            for m in p.matches(&doc) {
                let names: Vec<String> = if p.ends_wild() {
                    m.caps.last().cloned().into_iter().collect()
                } else {
                    match &m.value {
                        Value::Array(a) => a.iter().map(text).collect(),
                        Value::Null | Value::Object(_) => Vec::new(),
                        v => vec![text(v)],
                    }
                };
                let said = render(&k.as_, &BTreeMap::new(), &m.caps, None);
                for n in names {
                    out.entry(n).or_insert_with(|| said.clone());
                }
            }
        }
    }
    out
}

/// `in-set`: each entry at `key` whose name (its last capture) is in the set, and whose value
/// `allowed` does not match; `{value}` its value, `{set}` what the set says for its name. What
/// fails is the entry with its value: a value changed to another one that fails is the change's.
fn in_set(a: &KeyAssertion, doc: &Value, l: &Loaded, tree: &dyn Tree, side: Side) -> Vec<Failing> {
    let Some(set) = &a.set else { return Vec::new() };
    let names = set_names(set, tree, side);
    if names.is_empty() {
        return Vec::new();
    }
    let allowed = a.allowed.as_deref().and_then(re);
    let mut out = Vec::new();
    for (_, m) in all_matches(&paths(a.key.as_slice()), doc) {
        let Some(said) = m.caps.last().and_then(|n| names.get(n)) else {
            continue;
        };
        let value = text(&m.value);
        if allowed.as_ref().is_some_and(|r| r.is_match(&value)) {
            continue;
        }
        let what = format!("{}\0{value}", m.keys.join("."));
        let h = Hit::of(&m, l)
            .var("value", value.clone())
            .var("set", said.clone());
        out.push((what, h, None));
    }
    out
}

/// A version as `satisfies` reads it: `22`, `v22.11`, `22.11.0`; a partial version stands for
/// the newest release of its line.
fn full_version(raw: &str) -> Option<String> {
    let re = regex::Regex::new(r"^v?(\d+)(?:\.(\d+))?(?:\.(\d+))?$").expect("regex");
    let c = re.captures(raw.trim())?;
    let part = |i: usize| c.get(i).map_or("9999", |x| x.as_str());
    Some(format!("{}.{}.{}", &c[1], part(2), part(3)))
}

fn satisfies(
    a: &KeyAssertion,
    doc: &Value,
    l: &Loaded,
    tree: &dyn Tree,
    side: Side,
) -> Vec<Failing> {
    let Some(of) = &a.of else { return Vec::new() };
    let ps = paths(a.key.as_slice());
    let Some((_, m)) = all_matches(&ps, doc).into_iter().next() else {
        return Vec::new();
    };
    let raw = text(&m.value);
    let place = Place {
        file: of.file.clone(),
        format: of.format,
        table: None,
        always: true,
    };
    let other = load(tree, side, &of.file, &place);
    let Some(odoc) = other.doc else {
        return Vec::new();
    };
    let version = full_version(&raw);
    let mut out = Vec::new();
    for (_, r) in all_matches(&paths(of.key.as_slice()), &odoc) {
        let range = text(&r.value);
        if version
            .as_deref()
            .is_some_and(|v| crate::util::satisfies(v, &range))
        {
            continue;
        }
        let range_key = r.keys.join(".");
        let mut h = Hit::of(&m, l)
            .var("value", raw.clone())
            .var("range", range)
            .var("range_key", range_key.clone());
        h.at.clear();
        out.push((range_key, h, Some(of.file.clone())));
    }
    out
}

/// The lowest major version a range allows; None when it names no lower version (`*`,
/// `latest`, `workspace:`, a git source, `<5`).
pub fn lowest_major(spec: &str) -> Option<u64> {
    let re = regex::Regex::new(r"^(?:\^|~|>=|=|v)?[ \t]*v?([0-9]+)(?:[.]|[ \t]|$)").expect("regex");
    spec.split("||")
        .map(|a| re.captures(a.trim()).and_then(|c| c[1].parse::<u64>().ok()))
        .try_fold(None::<u64>, |best, m| {
            let m = m?;
            Some(Some(best.map_or(m, |b| b.min(m))))
        })
        .flatten()
}

fn same_major(a: &KeyAssertion, doc: &Value, l: &Loaded, rule: &str) -> (Vec<Failing>, Vec<Note>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    let Some((_, m)) = all_matches(&paths(a.key.as_slice()), doc)
        .into_iter()
        .next()
    else {
        return (out, notes);
    };
    let have = text(&m.value);
    let name = m.keys.last().cloned().unwrap_or_default();
    for w in a.with.as_ref().map(|w| w.as_slice()).unwrap_or(&[]) {
        let Some((_, o)) = all_matches(&paths(std::slice::from_ref(w)), doc)
            .into_iter()
            .next()
        else {
            continue;
        };
        let spec = text(&o.value);
        let other = o.keys.last().cloned().unwrap_or_default();
        let (Some(x), Some(y)) = (lowest_major(&have), lowest_major(&spec)) else {
            notes.push(
                Note::new(
                    NoteKind::NotEnforced,
                    format!(
                        "{}: {name} \"{have}\" and {other} \"{spec}\" are not both version ranges, so their majors were not compared",
                        l.path
                    ),
                )
                .for_rule(rule.to_owned()),
            );
            continue;
        };
        if x == y {
            continue;
        }
        let h = Hit::of(&o, l)
            .var("name", name.clone())
            .var("value", have.clone())
            .var("major", x.to_string())
            .var("with", other)
            .var("with_value", spec)
            .var("with_major", y.to_string());
        out.push((w.clone(), h, None));
    }
    (out, notes)
}

// ---------------------------------------------------------------- messages

/// `says` with its placeholders filled: the variables, `{1}`… (the wildcards' matches) and
/// `{entry.<path>}` (a key of the entry, its texts joined by spaces).
fn render(
    says: &str,
    vars: &BTreeMap<String, String>,
    caps: &[String],
    entry: Option<&Value>,
) -> String {
    let re = regex::Regex::new(r"\{([A-Za-z_0-9]+(?:\.[^{}]+)?)\}").expect("regex");
    re.replace_all(says, |c: &regex::Captures| {
        let name = &c[1];
        if let Ok(i) = name.parse::<usize>() {
            return caps.get(i.wrapping_sub(1)).cloned().unwrap_or_default();
        }
        if let Some(p) = name.strip_prefix("entry.") {
            let Some(e) = entry else { return String::new() };
            let Ok(path) = Path::parse(p) else {
                return String::new();
            };
            return path
                .matches(e)
                .iter()
                .flat_map(|m| match &m.value {
                    Value::Array(a) => a.iter().map(text).collect::<Vec<_>>(),
                    v => vec![text(v)],
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
        vars.get(name).cloned().unwrap_or_else(|| c[0].to_owned())
    })
    .into_owned()
}

pub use forge_packs::keys::validate;

#[cfg(test)]
mod tests;

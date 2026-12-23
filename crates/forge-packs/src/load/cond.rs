//! Compiling a wire condition at its site (spec 03): every reference resolved, every pattern and range compiled,
//! every atom checked against the site's time and the atoms it allows (03.6–03.8).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::VersionRange;

use crate::ids::{
    CapabilityId, DataName, EcosystemId, FactName, LanguageId, PackId, RoleName, RuleId, SourceName, ToolId,
};
use crate::issues::{FileRef, Issues, ptr};
use crate::load::globs;
use crate::model::condition::{Atom, Condition, DepOf, EvalTime, KeyAtom, KeyTest, Node, Site, Time};
use crate::model::data::EngineData;
use crate::model::values::{DataEntry, Globs, Pattern, Places};
use crate::wire::condition as w;
use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::KeyPath;

/// A fact as conditions see it.
#[derive(Debug, Clone)]
pub(crate) struct FactInfo {
    pub(crate) values: Vec<String>,
    pub(crate) time: EvalTime,
}

/// Every name an item may reference, once loaded.
#[derive(Debug, Default)]
pub(crate) struct Names {
    pub(crate) packs: BTreeSet<PackId>,
    pub(crate) roles: BTreeSet<RoleName>,
    pub(crate) rules: BTreeSet<RuleId>,
    pub(crate) capabilities: BTreeSet<CapabilityId>,
    pub(crate) facts: BTreeMap<FactName, FactInfo>,
    pub(crate) ecosystems: BTreeSet<EcosystemId>,
    pub(crate) sources: BTreeSet<SourceName>,
    pub(crate) languages: BTreeSet<LanguageId>,
    pub(crate) tools: BTreeSet<ToolId>,
    /// Every data name, with its merged entries by key.
    pub(crate) data: BTreeMap<DataName, BTreeMap<String, serde_json::Value>>,
    /// The data the engine itself reads (03.59–03.63).
    pub(crate) engine: EngineData,
    /// The data names some item reads (02.38).
    pub(crate) data_read: BTreeSet<DataName>,
}

/// A name an item references: it parses, and names something loaded (02.54).
pub(crate) trait Named: Sized {
    /// What it names, in "no <noun> X is loaded".
    const NOUN: &'static str;
    fn parse_name(s: &str) -> Result<Self, String>;
    fn is_loaded(&self, names: &Names) -> bool;
}

macro_rules! named {
    ($($t:ty, $noun:literal, |$names:ident, $id:ident| $loaded:expr;)*) => {$(
        impl Named for $t {
            const NOUN: &'static str = $noun;
            fn parse_name(s: &str) -> Result<Self, String> {
                <$t>::parse(s).map_err(|e| e.to_string())
            }
            fn is_loaded(&self, $names: &Names) -> bool {
                let $id = self;
                $loaded
            }
        }
    )*};
}

named! {
    PackId, "pack", |n, id| n.packs.contains(id);
    RoleName, "role", |n, id| n.roles.contains(id);
    RuleId, "rule", |n, id| n.rules.contains(id);
    CapabilityId, "capability", |n, id| n.capabilities.contains(id);
    FactName, "fact", |n, id| n.facts.contains_key(id);
    EcosystemId, "ecosystem", |n, id| n.ecosystems.contains(id);
    SourceName, "dependency source", |n, id| n.sources.contains(id);
    LanguageId, "language", |n, id| n.languages.contains(id);
    ToolId, "tool", |n, id| n.tools.contains(id);
    DataName, "data", |n, id| n.data.contains_key(id);
}

impl Names {
    /// A data name some item reads: it is loaded, and counts as read (02.38).
    pub(crate) fn data_name(
        &mut self,
        s: &str,
        file: &FileRef,
        pointer: String,
        issues: &mut Issues,
    ) -> Option<DataName> {
        let d: DataName = self.resolve(s, file, pointer, issues)?;
        self.data_read.insert(d.clone());
        Some(d)
    }

    /// A data entry named `<data>.<key>`: the data is loaded and has the key; it counts as read (02.38).
    pub(crate) fn data_entry(
        &mut self,
        s: &str,
        file: &FileRef,
        pointer: String,
        issues: &mut Issues,
    ) -> Option<DataEntry> {
        let Some((name, key)) = s.split_once('.') else {
            issues.error(file, pointer, format!("{s:?} is not <data>.<key>"));
            return None;
        };
        let name = self.data_name(name, file, pointer.clone(), issues)?;
        if !self.data.get(&name).is_some_and(|entries| entries.contains_key(key)) {
            issues.error(file, pointer, format!("the data {name} has no key {key} (02.54)"));
            return None;
        }
        Some(DataEntry::new(name, key.to_owned()))
    }

    /// The name `s` written at `pointer`, when it parses and names something loaded; else an issue there.
    pub(crate) fn resolve<T: Named>(&self, s: &str, file: &FileRef, pointer: String, issues: &mut Issues) -> Option<T> {
        match T::parse_name(s) {
            Ok(id) if id.is_loaded(self) => Some(id),
            Ok(_) => {
                issues.error(file, pointer, format!("no {} {s} is loaded (02.54)", T::NOUN));
                None
            }
            Err(e) => {
                issues.error(file, pointer, e);
                None
            }
        }
    }

    /// [`Names::resolve`] of a name written at `at`.
    fn at<T: Named>(&self, s: &str, at: &At<'_>, issues: &mut Issues) -> Option<T> {
        self.resolve(s, at.file, at.pointer.clone(), issues)
    }

    /// [`Names::resolve_all`] of a list written at `at`.
    fn all_at<T: Named>(&self, list: &[String], at: &At<'_>, issues: &mut Issues) -> Option<Vec<T>> {
        self.resolve_all(list, at.file, &at.pointer, issues)
    }

    /// Every name of `list`, written at `pointer`/i; `None` when one does not resolve.
    pub(crate) fn resolve_all<T: Named>(
        &self,
        list: &[String],
        file: &FileRef,
        pointer: &str,
        issues: &mut Issues,
    ) -> Option<Vec<T>> {
        let mut ok = true;
        let out = list
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let id = self.resolve(s, file, ptr(pointer, i), issues);
                ok &= id.is_some();
                id
            })
            .collect();
        ok.then_some(out)
    }
}

/// Where a condition is being compiled, for issues.
pub(crate) struct At<'a> {
    pub(crate) file: &'a FileRef,
    pub(crate) pointer: String,
    pub(crate) site: Site,
    /// The file a library entry's `key` atom reads when it names none.
    pub(crate) default_file: Option<&'a str>,
}

impl At<'_> {
    fn sub(&self, seg: impl std::fmt::Display) -> At<'_> {
        At { file: self.file, pointer: ptr(&self.pointer, seg), site: self.site, default_file: self.default_file }
    }
}

/// The condition written at `at` (absent: always), of the time `T` its site judges it at: an atom `T` or the site does
/// not take is an issue, and left out.
pub(crate) fn compile<T: Time>(
    c: Option<&w::Condition>,
    at: &At<'_>,
    names: &mut Names,
    issues: &mut Issues,
) -> Condition<T> {
    c.and_then(|c| node::<T>(c, at, names, issues)).map_or_else(Condition::always, Condition::of)
}

#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn pattern(text: &str, at: &At<'_>, issues: &mut Issues) -> Option<Pattern> {
    Pattern::new(text).map_err(|e| issues.error(at.file, at.pointer.clone(), e.to_string())).ok()
}

/// A pattern that may be left out; `Err` when it is given and does not compile.
fn optional_pattern(text: Option<&str>, at: &At<'_>, issues: &mut Issues) -> Result<Option<Pattern>, ()> {
    text.map(|t| pattern(t, at, issues).ok_or(())).transpose()
}

fn range(text: Option<&str>, at: &At<'_>, issues: &mut Issues) -> Result<Option<VersionRange>, ()> {
    match text {
        None => Ok(None),
        Some(t) => VersionRange::parse(t).map(Some).map_err(|e| {
            issues.error(at.file, at.pointer.clone(), format!("the version range {t:?} does not parse: {e}"))
        }),
    }
}

/// Checks an atom against its site, then adds it.
fn push<T: Time>(atoms: &mut Vec<Node>, atom: Atom, at: &At<'_>, issues: &mut Issues) {
    let kind = atom.kind();
    if !at.site.allows(kind) {
        issues.error(
            at.file,
            at.pointer.clone(),
            format!("the {} atom is not allowed in a {} (03.7)", kind.as_str(), at.site),
        );
        return;
    }
    if atom.time() > T::LATEST {
        let what = match &atom {
            Atom::Fact { fact, .. } => format!("the fact {fact} is a machine fact"),
            _ => format!("the {} atom reads the machine", kind.as_str()),
        };
        issues.error(at.file, at.pointer.clone(), format!("a {} is judged at plan time: {what} (03.6)", at.site));
        return;
    }
    atoms.push(Node::Atom(atom));
}

/// A condition's tree: its `all`, `any` and `not`, then its atoms, in this order. A bad `env` or `local_file`
/// pattern drops the whole condition.
fn node<T: Time>(c: &w::Condition, at: &At<'_>, names: &mut Names, issues: &mut Issues) -> Option<Node> {
    let mut out: Vec<Node> = Vec::new();
    if let Some(list) = &c.all {
        out.push(Node::All(nodes::<T>(list, &at.sub("all"), names, issues)));
    }
    if let Some(list) = &c.any {
        out.push(Node::Any(nodes::<T>(list, &at.sub("any"), names, issues)));
    }
    if let Some(n) = c.not.as_ref().and_then(|inner| node::<T>(inner, &at.sub("not"), names, issues)) {
        out.push(Node::Not(Box::new(n)));
    }
    let o = &mut out;
    add::<T>(o, at.sub("files"), issues, |at, issues| files_atom(c.files.as_ref()?, at, issues));
    add::<T>(o, at.sub("sources"), issues, |at, issues| globs_at(c.sources.as_ref()?, at, issues).map(Atom::Sources));
    add::<T>(o, at.sub("content"), issues, |at, issues| content_atom(c.content.as_ref()?, at, names, issues));
    add::<T>(o, at.sub("key"), issues, |at, issues| {
        key_atom(c.key.as_ref()?, at, &names.engine, issues).map(Atom::Key)
    });
    add::<T>(o, at.sub("dep"), issues, |at, issues| dep_atom(c.dep.as_ref()?, at, names, issues));
    add::<T>(o, at.sub("declares"), issues, |at, issues| {
        names.at(c.declares.as_ref()?, at, issues).map(Atom::Declares)
    });
    add::<T>(o, at.sub("library"), issues, |at, issues| names.at(c.library.as_ref()?, at, issues).map(Atom::Library));
    add::<T>(o, at.sub("published"), issues, |at, issues| {
        names.at(c.published.as_ref()?, at, issues).map(Atom::Published)
    });
    for (name, values) in c.facts.iter().flatten() {
        add::<T>(o, at.sub("facts").sub(name), issues, |at, issues| fact_atom(name, values, at, names, issues));
    }
    add::<T>(o, at.sub("packs"), issues, |at, issues| names.all_at(c.packs.as_ref()?, at, issues).map(Atom::Packs));
    add::<T>(o, at.sub("roles"), issues, |at, issues| names.all_at(c.roles.as_ref()?, at, issues).map(Atom::Roles));
    add::<T>(o, at.sub("rules"), issues, |at, issues| names.all_at(c.rules.as_ref()?, at, issues).map(Atom::Rules));
    add::<T>(o, at.sub("configured"), issues, |at, issues| {
        names.all_at(c.configured.as_ref()?, at, issues).map(Atom::Configured)
    });
    add::<T>(o, at.sub("environment"), issues, |at, issues| {
        names.at(c.environment.as_ref()?, at, issues).map(Atom::Environment)
    });
    add::<T>(o, at.sub("unit"), issues, |_, _| Some(Atom::Unit(c.unit.clone()?.into_vec())));
    if let Some(e) = &c.env {
        let at = at.sub("env");
        let matches = optional_pattern(e.matches.as_deref(), &at.sub("matches"), issues).ok()?;
        push::<T>(&mut out, Atom::Env { var: e.var.clone(), matches }, &at, issues);
    }
    if let Some(l) = &c.local_file {
        let at = at.sub("local_file");
        let pat = optional_pattern(l.pattern.as_deref(), &at.sub("pattern"), issues).ok()?;
        let places = Places::new(l.places.as_ref());
        push::<T>(&mut out, Atom::LocalFile { file: l.file.clone(), pattern: pat, places }, &at, issues);
    }
    if out.len() == 1 { out.pop() } else { Some(Node::All(out)) }
}

/// The trees of an `all` or `any` list.
fn nodes<T: Time>(list: &[w::Condition], at: &At<'_>, names: &mut Names, issues: &mut Issues) -> Vec<Node> {
    list.iter().enumerate().filter_map(|(i, c)| node::<T>(c, &at.sub(i), names, issues)).collect()
}

/// Compiles the atom at `at` with `atom` (none when its field is absent or does not compile), then adds it.
fn add<T: Time>(
    out: &mut Vec<Node>,
    at: At<'_>,
    issues: &mut Issues,
    atom: impl FnOnce(&At<'_>, &mut Issues) -> Option<Atom>,
) {
    if let Some(a) = atom(&at, issues) {
        push::<T>(out, a, &at, issues);
    }
}

fn globs_at(list: &[String], at: &At<'_>, issues: &mut Issues) -> Option<Globs> {
    globs::files(list).map_err(|e| issues.error(at.file, at.pointer.clone(), e)).ok()
}

fn files_atom(files: &w::FilesAtom, at: &At<'_>, issues: &mut Issues) -> Option<Atom> {
    let (list, places) = match files {
        w::FilesAtom::Globs(g) => (g, None),
        w::FilesAtom::In(f) => (&f.globs, Some(f.places.clone().into_vec())),
    };
    Some(Atom::Files { globs: globs_at(list, at, issues)?, places: Places::new(places.as_ref()) })
}

/// The lines a `content` atom looks for: its own `pattern`, or the one a data entry holds (`data`).
fn content_atom(ca: &w::ContentAtom, at: &At<'_>, names: &mut Names, issues: &mut Issues) -> Option<Atom> {
    let files = globs_at(&ca.files, &at.sub("files"), issues);
    let pattern = match (&ca.pattern, &ca.data) {
        (Some(p), None) => pattern(p, &at.sub("pattern"), issues),
        (None, Some(d)) => {
            let at = at.sub("data");
            let entry = names.data_entry(d, at.file, at.pointer.clone(), issues)?;
            match &names.data[entry.data()][entry.key()] {
                serde_json::Value::String(p) => pattern(p, &at, issues),
                _ => {
                    issues.error(at.file, at.pointer, format!("the data entry {entry} is no pattern"));
                    None
                }
            }
        }
        _ => {
            issues.error(at.file, at.pointer.clone(), "a content atom has one of pattern and data");
            None
        }
    };
    Some(Atom::Content { files: files?, pattern: pattern?, places: Places::new(ca.places.as_ref()) })
}

fn dep_atom(d: &w::DepAtom, at: &At<'_>, names: &Names, issues: &mut Issues) -> Option<Atom> {
    let of = match (&d.ecosystem, &d.source) {
        (Some(e), None) => names.resolve(e, at.file, ptr(&at.pointer, "ecosystem"), issues).map(DepOf::Ecosystem),
        (None, Some(s)) => names.resolve(s, at.file, ptr(&at.pointer, "source"), issues).map(DepOf::Source),
        _ => {
            issues.error(at.file, at.pointer.clone(), "a dep atom names one of ecosystem and source");
            None
        }
    }?;
    let range = range(d.version.as_deref(), &at.sub("version"), issues).ok()?;
    Some(Atom::Dep { of, names: d.name.clone().into_vec(), range, places: Places::new(d.places.as_ref()) })
}

/// A `facts` entry: a declared fact, and values it can take (03.8).
fn fact_atom(
    name: &str,
    values: &crate::wire::OneOrMany<String>,
    at: &At<'_>,
    names: &Names,
    issues: &mut Issues,
) -> Option<Atom> {
    let f = names.at::<FactName>(name, at, issues)?;
    let (fact, info) = names.facts.get_key_value(&f)?;
    let values = values.clone().into_vec();
    let unknown: Vec<&str> = values.iter().filter(|v| !info.values.contains(v)).map(String::as_str).collect();
    if !unknown.is_empty() {
        let (unknown, known) = (unknown.join(", "), info.values.join(", "));
        let why = format!("the fact {fact} cannot take {unknown} (its values: {known}) (03.8)");
        issues.error(at.file, at.pointer.clone(), why);
        return None;
    }
    Some(Atom::Fact { fact: fact.clone(), values, time: info.time })
}

fn key_atom(k: &w::KeyAtom, at: &At<'_>, engine: &EngineData, issues: &mut Issues) -> Option<KeyAtom> {
    let file = match (&k.file, at.default_file) {
        (Some(f), _) => f.clone(),
        (None, Some(d)) => d.to_owned(),
        (None, None) => {
            issues.error(
                at.file,
                at.pointer.clone(),
                "a key atom names its file (only a library entry's may leave it out)",
            );
            return None;
        }
    };
    let Some(format) = k.format.or_else(|| engine.format_of(&file)) else {
        issues.error(
            at.file,
            at.pointer.clone(),
            format!("{file} has no format: give format, or a config-formats entry for its name or extension (03.59)"),
        );
        return None;
    };
    let mut tests = Vec::new();
    if let Some(is) = k.is {
        tests.push(KeyTest::Is(is));
    }
    if let Some(v) = &k.equals {
        tests.push(KeyTest::Equals(v.clone()));
    }
    if k.nonempty.is_some() {
        tests.push(KeyTest::NonEmpty);
    }
    if let Some(m) = &k.matches {
        tests.push(KeyTest::ItemMatches(pattern(m, &at.sub("matches"), issues)?));
    }
    let key = KeyPath::parse(&k.at).map_err(|e| issues.error(at.file, ptr(&at.pointer, "at"), e)).ok()?;
    let file_glob = Glob::new(&file, Dialect::FILES)
        .map_err(|e| issues.error(at.file, ptr(&at.pointer, "file"), e.to_string()))
        .ok()?;
    Some(KeyAtom {
        file,
        file_glob: Box::new(file_glob),
        format,
        at: key,
        tests,
        places: Places::new(k.places.as_ref()),
    })
}

//! Compiling a wire condition at its site (spec 03): every reference resolved, every pattern and range compiled,
//! every atom checked against the site's time and the atoms it allows (03.6–03.8).

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{
    CapabilityId, DataName, EcosystemId, FactName, LanguageId, PackId, RoleName, RuleId, SourceName, ToolId,
};
use crate::issues::{FileRef, Issues, RefusedEntry, ptr};
use crate::load::globs;
use crate::model::condition::{Atom, Condition, DepOf, DepOn, EvalTime, KeyAtom, KeyTest, Node, Site, Time};
use crate::model::data::EngineData;
use crate::model::package::Package;
use crate::model::values::{Anchor, DataEntry, FilePattern, LiteralPath, Pattern, Places};
use crate::wire::OneOrMany;
use crate::wire::condition as w;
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
    /// The ecosystems' manager facts (03.8).
    pub(crate) managers: BTreeSet<FactName>,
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

    /// [`Names::resolve_all`] of a list written at `at`, if it is.
    fn all_at<T: Named>(&self, list: &Option<OneOrMany<String>>, at: &At<'_>, issues: &mut Issues) -> Option<Vec<T>> {
        self.resolve_all(list.as_ref()?.as_slice(), at.file, &at.pointer, issues)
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
}

impl At<'_> {
    fn sub(&self, seg: impl std::fmt::Display) -> At<'_> {
        At { file: self.file, pointer: ptr(&self.pointer, seg), site: self.site }
    }

    fn refuse(&self, why: impl Into<String>, issues: &mut Issues) {
        issues.error(self.file, self.pointer.clone(), why);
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

/// A condition's tree: its `all`, `any` and `not`, then its atoms, in this order.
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
    check_beside(c, at, issues);
    let places = &Places::new(c.places.as_ref());
    let o = &mut out;
    add::<T>(o, at.sub("files"), issues, |_, issues| files_atom(c, places, at, names, issues));
    add::<T>(o, at.sub("key"), issues, |at, issues| key_atom(c, places, at, &names.engine, issues).map(Atom::Key));
    add::<T>(o, at.sub("dep"), issues, |at, issues| dep_atom(c.dep.as_ref()?.as_slice(), places, at, names, issues));
    for (name, values) in c.facts.iter().flatten() {
        let atom = |at: &At<'_>, issues: &mut Issues| fact_atom((name, values), places, at, names, issues);
        add::<T>(o, at.sub("facts").sub(name), issues, atom);
    }
    add::<T>(o, at.sub("packs"), issues, |at, issues| names.all_at(&c.packs, at, issues).map(Atom::Packs));
    add::<T>(o, at.sub("rules"), issues, |at, issues| names.all_at(&c.rules, at, issues).map(Atom::Rules));
    add::<T>(o, at.sub("configured"), issues, |at, issues| {
        names.all_at(&c.configured, at, issues).map(Atom::Configured)
    });
    add::<T>(o, at.sub("environment"), issues, |at, issues| {
        names.at(c.environment.as_ref()?, at, issues).map(Atom::Environment)
    });
    add::<T>(o, at.sub("installed"), issues, |at, issues| {
        let packages = c.installed.as_ref()?.as_slice();
        let ecosystems: Vec<String> = packages.iter().map(|p| p.ecosystem.to_string()).collect();
        names.resolve_all::<EcosystemId>(&ecosystems, at.file, &at.pointer, issues)?;
        Some(Atom::Installed { packages: packages.to_vec(), places: places.clone() })
    });
    add::<T>(o, at.sub("unit"), issues, |_, _| Some(Atom::Unit(c.unit.clone()?.into_vec())));
    for (var, matches) in c.env.iter().flatten() {
        add::<T>(o, at.sub("env").sub(var), issues, |at, issues| {
            Some(Atom::Env { var: var.clone(), matches: pattern(matches, at, issues)? })
        });
    }
    if out.len() == 1 { out.pop() } else { Some(Node::All(out)) }
}

/// The keys that say more of another one stand beside it.
fn check_beside(c: &w::Condition, at: &At<'_>, issues: &mut Issues) {
    let (files, key) = (c.files.is_some(), c.key.is_some());
    let of = [
        ("content", c.content.is_some(), files, "files"),
        ("git_ignored", c.git_ignored.is_some(), files, "files"),
        ("file", c.file.is_some(), key, "key"),
        ("is", c.is.is_some(), key, "key"),
        ("equals", c.equals.is_some(), key, "key"),
        ("matches", c.matches.is_some(), key, "key"),
    ];
    for (name, _, _, beside) in of.into_iter().filter(|(_, given, held, _)| *given && !held) {
        at.sub(name).refuse(format!("{name} is written beside {beside}"), issues);
    }
    let looked_for = [files, key, c.dep.is_some(), c.installed.is_some(), c.facts.is_some()]
        .into_iter()
        .filter(|given| *given)
        .count();
    if c.places.is_some() && looked_for != 1 {
        at.sub("in").refuse("in is written beside one of files, key, dep, installed and facts", issues);
    }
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

/// The `files` of the condition at `at`, with what stands beside them.
fn files_atom(c: &w::Condition, places: &Places, at: &At<'_>, names: &mut Names, issues: &mut Issues) -> Option<Atom> {
    let list = c.files.as_ref()?.as_slice();
    let refused = |e: RefusedEntry, issues: &mut Issues| at.sub("files").sub(e.index).refuse(e.why, issues);
    let content = match &c.content {
        None => None,
        Some(lines) => Some(content(lines, &at.sub("content"), names, issues)?),
    };
    let places = places.clone();
    if c.git_ignored.is_some() {
        let files = RefusedEntry::each(list, |f| LiteralPath::try_from(f.clone()));
        return Some(Atom::LocalFiles { files: files.map_err(|e| refused(e, issues)).ok()?, content, places });
    }
    let files = globs::patterns(list, &names.roles).map_err(|e| refused(e, issues)).ok()?;
    let anchored = |e: &FilePattern| matches!(e, FilePattern::Glob { anchor: Anchor::Repository, .. });
    if let Some(index) = files.entries().iter().position(anchored) {
        let why =
            "a condition's files are of the places it looks in: write `in: repository`, not a leading /".to_owned();
        refused(RefusedEntry { index, why }, issues);
        return None;
    }
    Some(Atom::Files { files, content, places })
}

/// The lines looked for: a pattern, or the one a data entry holds (`data`).
fn content(lines: &w::Lines, at: &At<'_>, names: &mut Names, issues: &mut Issues) -> Option<Pattern> {
    let entry = match lines {
        w::Lines::Regex(p) => return pattern(p, at, issues),
        w::Lines::Data(d) => names.data_entry(&d.data, at.file, ptr(&at.pointer, "data"), issues)?,
    };
    match &names.data[entry.data()][entry.key()] {
        serde_json::Value::String(p) => pattern(p, &at.sub("data"), issues),
        _ => {
            at.sub("data").refuse(format!("the data entry {entry} is no pattern"), issues);
            None
        }
    }
}

fn dep_atom(list: &[Package], places: &Places, at: &At<'_>, names: &Names, issues: &mut Issues) -> Option<Atom> {
    let one = |package: &Package| {
        let source = SourceName::parse(&package.of).ok().filter(|s| s.is_loaded(names));
        let of = match EcosystemId::parse(&package.of).ok().filter(|e| e.is_loaded(names)) {
            Some(e) => DepOf::Ecosystem(e),
            None => DepOf::Source(source?),
        };
        Some(DepOn { of, package: package.clone() })
    };
    let mut packages = Vec::new();
    for (i, package) in list.iter().enumerate() {
        let Some(p) = one(package) else {
            at.sub(i).refuse(format!("no ecosystem or dependency source {} is loaded (02.54)", package.of), issues);
            return None;
        };
        packages.push(p);
    }
    Some(Atom::Dep { packages, places: places.clone() })
}

/// A `facts` entry: a declared fact, and values it can take (03.8).
fn fact_atom(
    (name, values): (&String, &OneOrMany<String>),
    places: &Places,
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
    Some(Atom::Fact { fact: fact.clone(), values, places: places.clone(), time: info.time })
}

/// Why the keys of `file` cannot be read: `config-formats` has no entry for it.
pub(crate) fn no_format(file: &str) -> String {
    format!("{file} has no format: a config-formats entry for its name or extension gives it (03.59)")
}

fn key_atom(
    c: &w::Condition,
    places: &Places,
    at: &At<'_>,
    engine: &EngineData,
    issues: &mut Issues,
) -> Option<KeyAtom> {
    let key = c.key.as_ref()?;
    let Some(file) = &c.file else {
        at.refuse("a key is looked for in a file: name it beside, `file: package.json`", issues);
        return None;
    };
    let Some(format) = engine.format_of(file) else {
        at.refuse(no_format(file), issues);
        return None;
    };
    let is = c.is.map(KeyTest::Is);
    let equals = c.equals.clone().map(KeyTest::Equals);
    let matches = match &c.matches {
        Some(m) => Some(KeyTest::ItemMatches(pattern(m, at, issues)?)),
        None => None,
    };
    let key = KeyPath::parse(key).map_err(|e| at.refuse(e, issues)).ok()?;
    LiteralPath::try_from(file.clone()).map_err(|e| at.refuse(e, issues)).ok()?;
    let tests = [is, equals, matches].into_iter().flatten().collect();
    Some(KeyAtom { file: file.clone(), format, at: key, tests, places: places.clone() })
}

//! Compiling a wire condition at its site (spec 03): every reference resolved, every pattern and range compiled,
//! every atom checked against the site's time and the atoms it allows (03.6–03.8).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::VersionRange;

use crate::ids::{EcosystemId, FactName, PackId, RoleName, RuleId, SourceName};
use crate::issues::{FileRef, Issues, ptr};
use crate::load::globs;
use crate::model::condition::{Atom, Condition, EvalTime, KeyAtom, KeyTest, Node, Plan, Run, Site, ValueKind};
use crate::model::values::{DataFormat, KeyPath, Pattern, Place, Places};
use crate::wire::condition as w;

/// A fact as conditions see it.
#[derive(Debug, Clone)]
pub(crate) struct FactInfo {
    pub(crate) values: Vec<String>,
    pub(crate) time: EvalTime,
}

/// Every name a condition may reference.
#[derive(Debug, Default)]
pub(crate) struct Names {
    pub(crate) packs: BTreeSet<PackId>,
    pub(crate) roles: BTreeSet<RoleName>,
    pub(crate) rules: BTreeSet<RuleId>,
    pub(crate) facts: BTreeMap<FactName, FactInfo>,
    pub(crate) ecosystems: BTreeSet<EcosystemId>,
    pub(crate) sources: BTreeSet<SourceName>,
    pub(crate) languages: BTreeSet<crate::ids::LanguageId>,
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

pub(crate) fn plan(c: Option<&w::Condition>, at: &At<'_>, names: &Names, issues: &mut Issues) -> Condition<Plan> {
    debug_assert_eq!(at.site.time(), EvalTime::Plan);
    match c.and_then(|c| node(c, at, names, issues)) {
        // Compile refused every run atom at a plan site already, so this holds; a refused tree degrades to
        // `always` after its issue was recorded.
        Some(n) => Condition::<Plan>::try_from_node(n).unwrap_or_else(|_| Condition::always()),
        None => Condition::always(),
    }
}

pub(crate) fn run(c: Option<&w::Condition>, at: &At<'_>, names: &Names, issues: &mut Issues) -> Condition<Run> {
    match c.and_then(|c| node(c, at, names, issues)) {
        Some(n) => Condition::from_tree(n),
        None => Condition::always(),
    }
}

/// The packs a condition names positively (outside any `not`): the packs an item's pack composes through its
/// `when` (02.21).
pub(crate) fn positive_packs(c: &w::Condition) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(p) = &c.packs {
        out.extend(p.iter().cloned());
    }
    for child in c.all.iter().flatten().chain(c.any.iter().flatten()) {
        out.extend(positive_packs(child));
    }
    out
}

/// Every fact a condition names (for fact dependencies, 03.31).
pub(crate) fn facts_named(c: &w::Condition) -> Vec<String> {
    let mut out: Vec<String> = c.facts.iter().flat_map(|f| f.keys().cloned()).collect();
    for child in c.all.iter().flatten().chain(c.any.iter().flatten()).chain(c.not.as_deref()) {
        out.extend(facts_named(child));
    }
    out
}

/// Whether a condition holds a run atom (`env`, `local_file`).
pub(crate) fn has_run_atom(c: &w::Condition) -> bool {
    c.env.is_some()
        || c.local_file.is_some()
        || c.all.iter().flatten().chain(c.any.iter().flatten()).chain(c.not.as_deref()).any(has_run_atom)
}

fn places(p: Option<&Vec<w::Place>>) -> Places {
    Places::new(
        p.map(|v| {
            v.iter()
                .map(|p| match p {
                    w::Place::Unit => Place::Unit,
                    w::Place::Project => Place::Project,
                })
                .collect()
        })
        .unwrap_or_default(),
    )
}

fn pattern(text: &str, at: &At<'_>, issues: &mut Issues) -> Option<Pattern> {
    Pattern::new(text).map_err(|e| issues.error(at.file, at.pointer.clone(), e)).ok()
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
fn push(atoms: &mut Vec<Node>, atom: Atom, at: &At<'_>, issues: &mut Issues) {
    let kind = atom.kind();
    if !at.site.allows(kind) {
        issues.error(
            at.file,
            at.pointer.clone(),
            format!("the {} atom is not allowed in a {} (03.7)", kind.as_str(), at.site),
        );
        return;
    }
    if at.site.time() == EvalTime::Plan && atom.time() == EvalTime::Run {
        let what = match &atom {
            Atom::Fact { fact, .. } => format!("the fact {fact} is a machine fact"),
            _ => format!("the {} atom reads the machine", kind.as_str()),
        };
        issues.error(at.file, at.pointer.clone(), format!("a {} is judged at plan time: {what} (03.6)", at.site));
        return;
    }
    atoms.push(Node::Atom(atom));
}

fn node(c: &w::Condition, at: &At<'_>, names: &Names, issues: &mut Issues) -> Option<Node> {
    let mut out: Vec<Node> = Vec::new();
    if let Some(list) = &c.all {
        let at = at.sub("all");
        let kids = list.iter().enumerate().filter_map(|(i, c)| node(c, &at.sub(i), names, issues)).collect();
        out.push(Node::All(kids));
    }
    if let Some(list) = &c.any {
        let at = at.sub("any");
        let kids = list.iter().enumerate().filter_map(|(i, c)| node(c, &at.sub(i), names, issues)).collect();
        out.push(Node::Any(kids));
    }
    if let Some(inner) = &c.not
        && let Some(n) = node(inner, &at.sub("not"), names, issues)
    {
        out.push(Node::Not(Box::new(n)));
    }
    if let Some(files) = &c.files {
        let at = at.sub("files");
        let (list, p) = match files {
            w::FilesAtom::Globs(g) => (g, None),
            w::FilesAtom::In(f) => (&f.globs, Some(f.places.clone().into_vec())),
        };
        match globs::files(list) {
            Ok(globs) => push(&mut out, Atom::Files { globs, places: places(p.as_ref()) }, &at, issues),
            Err(e) => issues.error(at.file, at.pointer.clone(), e),
        }
    }
    if let Some(list) = &c.sources {
        let at = at.sub("sources");
        match globs::files(list) {
            Ok(g) => push(&mut out, Atom::Sources(g), &at, issues),
            Err(e) => issues.error(at.file, at.pointer.clone(), e),
        }
    }
    if let Some(ca) = &c.content {
        let at = at.sub("content");
        let files = globs::files(&ca.files).map_err(|e| issues.error(at.file, ptr(&at.pointer, "files"), e)).ok();
        let pat = pattern(&ca.pattern, &at.sub("pattern"), issues);
        if let (Some(files), Some(pattern)) = (files, pat) {
            push(&mut out, Atom::Content { files, pattern, places: places(ca.places.as_ref()) }, &at, issues);
        }
    }
    if let Some(k) = &c.key {
        let at = at.sub("key");
        if let Some(atom) = key_atom(k, &at, issues) {
            push(&mut out, Atom::Key(atom), &at, issues);
        }
    }
    if let Some(d) = &c.dep {
        let at = at.sub("dep");
        if let Some(eco) = ecosystem(&d.ecosystem, &at.sub("ecosystem"), names, issues)
            && let Ok(range) = range(d.version.as_deref(), &at.sub("version"), issues)
        {
            let names = d.name.clone().into_vec();
            push(&mut out, Atom::Dep { ecosystem: eco, names, range }, &at, issues);
        }
    }
    if let Some(p) = &c.pin {
        let at = at.sub("pin");
        if let Ok(range) = range(p.version.as_deref(), &at.sub("version"), issues) {
            push(
                &mut out,
                Atom::Pin { manager: p.manager.clone(), range, places: places(p.places.as_ref()) },
                &at,
                issues,
            );
        }
    }
    if let Some(s) = &c.declares {
        let at = at.sub("declares");
        match SourceName::parse(s) {
            Ok(n) if names.sources.contains(&n) => push(&mut out, Atom::Declares(n), &at, issues),
            Ok(n) => issues.error(at.file, at.pointer.clone(), format!("no dependency source is named {n} (02.54)")),
            Err(e) => issues.error(at.file, at.pointer.clone(), e.to_string()),
        }
    }
    if let Some(e) = &c.library {
        let at = at.sub("library");
        if let Some(eco) = ecosystem(e, &at, names, issues) {
            push(&mut out, Atom::Library(eco), &at, issues);
        }
    }
    if let Some(e) = &c.published {
        let at = at.sub("published");
        if let Some(eco) = ecosystem(e, &at, names, issues) {
            push(&mut out, Atom::Published(eco), &at, issues);
        }
    }
    if let Some(facts) = &c.facts {
        let at = at.sub("facts");
        for (name, values) in facts {
            let at = at.sub(name);
            let fact = match FactName::parse(name) {
                Ok(f) => f,
                Err(e) => {
                    issues.error(at.file, at.pointer.clone(), e.to_string());
                    continue;
                }
            };
            let Some(info) = names.facts.get(&fact) else {
                issues.error(at.file, at.pointer.clone(), format!("no fact {fact} is declared (02.54)"));
                continue;
            };
            let values = values.clone().into_vec();
            let unknown: Vec<&String> = values.iter().filter(|v| !info.values.contains(v)).collect();
            if !unknown.is_empty() {
                issues.error(
                    at.file,
                    at.pointer.clone(),
                    format!(
                        "the fact {fact} cannot take {} (its values: {}) (03.8)",
                        join(&unknown),
                        info.values.join(", ")
                    ),
                );
                continue;
            }
            push(&mut out, Atom::Fact { fact, values, time: info.time }, &at, issues);
        }
    }
    if let Some(list) = &c.packs {
        let at = at.sub("packs");
        let ids = resolve(list, &at, issues, |s| {
            PackId::parse(s)
                .map_err(|e| e.to_string())
                .map(|id| names.packs.contains(&id).then_some(id))
                .map(|o| (o, "pack"))
        });
        if let Some(ids) = ids {
            push(&mut out, Atom::Packs(ids), &at, issues);
        }
    }
    if let Some(list) = &c.roles {
        let at = at.sub("roles");
        if let Some(ids) = resolve(list, &at, issues, |s| {
            RoleName::parse(s)
                .map_err(|e| e.to_string())
                .map(|id| names.roles.contains(&id).then_some(id))
                .map(|o| (o, "role"))
        }) {
            push(&mut out, Atom::Roles(ids), &at, issues);
        }
    }
    if let Some(list) = &c.rules {
        let at = at.sub("rules");
        if let Some(ids) = resolve(list, &at, issues, |s| {
            RuleId::parse(s)
                .map_err(|e| e.to_string())
                .map(|id| names.rules.contains(&id).then_some(id))
                .map(|o| (o, "rule"))
        }) {
            push(&mut out, Atom::Rules(ids), &at, issues);
        }
    }
    if let Some(e) = &c.env {
        let at = at.sub("env");
        let matches = match &e.matches {
            Some(m) => Some(pattern(m, &at.sub("matches"), issues)?),
            None => None,
        };
        push(&mut out, Atom::Env { var: e.var.clone(), matches }, &at, issues);
    }
    if let Some(l) = &c.local_file {
        let at = at.sub("local_file");
        let pat = match &l.pattern {
            Some(m) => Some(pattern(m, &at.sub("pattern"), issues)?),
            None => None,
        };
        push(
            &mut out,
            Atom::LocalFile { file: l.file.clone(), pattern: pat, places: places(l.places.as_ref()) },
            &at,
            issues,
        );
    }
    if out.len() == 1 { out.pop() } else { Some(Node::All(out)) }
}

fn join(v: &[&String]) -> String {
    v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
}

/// Resolves a list of ids: `lookup` parses one and says whether it is loaded (`None`: not), with the kind's name.
fn resolve<T>(
    list: &[String],
    at: &At<'_>,
    issues: &mut Issues,
    lookup: impl Fn(&str) -> Result<(Option<T>, &'static str), String>,
) -> Option<Vec<T>> {
    let mut out = Vec::new();
    let mut ok = true;
    for (i, s) in list.iter().enumerate() {
        match lookup(s) {
            Ok((Some(id), _)) => out.push(id),
            Ok((None, what)) => {
                ok = false;
                issues.error(at.file, ptr(&at.pointer, i), format!("no {what} {s} is loaded (02.54)"));
            }
            Err(e) => {
                ok = false;
                issues.error(at.file, ptr(&at.pointer, i), e);
            }
        }
    }
    ok.then_some(out)
}

pub(crate) fn ecosystem(s: &str, at: &At<'_>, names: &Names, issues: &mut Issues) -> Option<EcosystemId> {
    match EcosystemId::parse(s) {
        Ok(e) if names.ecosystems.contains(&e) => Some(e),
        Ok(e) => {
            issues.error(at.file, at.pointer.clone(), format!("no ecosystem {e} is declared (03.53)"));
            None
        }
        Err(e) => {
            issues.error(at.file, at.pointer.clone(), e.to_string());
            None
        }
    }
}

fn key_atom(k: &w::KeyAtom, at: &At<'_>, issues: &mut Issues) -> Option<KeyAtom> {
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
    let format = match k.format {
        Some(w::KeyFormat::Toml) => DataFormat::Toml,
        Some(w::KeyFormat::Json) => DataFormat::Json,
        Some(w::KeyFormat::Jsonc) => DataFormat::Jsonc,
        Some(w::KeyFormat::Yaml) => DataFormat::Yaml,
        Some(w::KeyFormat::Ini) => DataFormat::Ini,
        None => match DataFormat::from_extension(&file) {
            Some(f) => f,
            None => {
                issues.error(
                    at.file,
                    at.pointer.clone(),
                    format!("the format of {file} is not implied by its extension: give format"),
                );
                return None;
            }
        },
    };
    let mut tests = Vec::new();
    if let Some(is) = k.is {
        tests.push(KeyTest::Is(match is {
            w::ValueKind::String => ValueKind::String,
            w::ValueKind::List => ValueKind::List,
            w::ValueKind::Table => ValueKind::Table,
            w::ValueKind::Bool => ValueKind::Bool,
            w::ValueKind::Number => ValueKind::Number,
            w::ValueKind::Null => ValueKind::Null,
        }));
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
    Some(KeyAtom { file, format, at: KeyPath::new(k.at.clone()), tests, places: places(k.places.as_ref()) })
}

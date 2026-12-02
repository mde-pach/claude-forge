//! Ecosystem data (§5.3, §5.4): what detection knows of package managers, manifests, locks,
//! workspaces, libraries, Compose and Testcontainers. Each pack holding such knowledge has an
//! `ecosystem.yaml` (`packs/python/uv/ecosystem.yaml`); a local pack may have one too
//! (`.forge/packs/<id>/ecosystem.yaml`). Detection runs before packs are selected, so these
//! files are read on their own, never with the packs: the built-in ones once per process from
//! the embedded tree (listed at build time), the local ones from disk.
//!
//! Order across packs is a `rank` (lower first); two entries of one kind with one rank are an
//! error, except that a local entry with a built-in entry's rank replaces it.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use indexmap::IndexMap;
use serde::Deserialize;

use crate::error::{ErrorKind, LoadError};
use crate::model::{Ecosystem, OneOrMany};
use crate::tree::{Disk, Tree, join};

/// The packs' data file.
pub const FILE: &str = "ecosystem.yaml";

/// Code a built-in pack's ecosystem declares (`ecosystems.<id>.code.<kind>.<name>`), as the build
/// script indexed it: what reads the ecosystem's manifest entries (`forms`), its locks (`locks`)
/// and readies a copy of its environment (`prepare`). The code is the declaring pack's, in
/// `forge-ecosystems` (`crates/forge-ecosystems/src/<pack>/`), registered from these
/// declarations ([`crate::for_each_form`], [`crate::for_each_lock_reader`],
/// [`crate::for_each_prepare`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EcosystemCode {
    pub kind: &'static str,
    pub name: &'static str,
    pub ecosystem: &'static str,
    pub pack: &'static str,
    pub description: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/ecosystem_code.rs"));

/// The code the built-in packs' ecosystems declare.
pub fn builtin_code() -> &'static [EcosystemCode] {
    BUILTIN_CODE
}

/// The built-in code of `kind` called `name`.
pub fn find_code(kind: &str, name: &str) -> Option<&'static EcosystemCode> {
    BUILTIN_CODE
        .iter()
        .find(|c| c.kind == kind && c.name == name)
}

/// One `ecosystem.yaml`, or several merged.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    /// The package ecosystems this file declares, by id (§5.3): what `ecosystem:` fields name.
    #[serde(default)]
    pub ecosystems: IndexMap<String, EcosystemDecl>,
    /// Facts this file declares (§5.4), in order: a signal's `facts` names earlier ones.
    #[serde(default)]
    pub facts: IndexMap<String, Fact>,
    /// Signals by fact: the first that holds, by rank, gives the value.
    #[serde(default)]
    pub signals: IndexMap<String, Vec<Signal>>,
    /// Where a package declares its dependencies, by rank.
    #[serde(default)]
    pub dependencies: Vec<DepSource>,
    /// Lock files resolving versions at the root, by rank.
    #[serde(default)]
    pub locks: Vec<Lock>,
    #[serde(default)]
    pub workspaces: Workspaces,
    /// When a package is a library published to an ecosystem.
    #[serde(default)]
    pub libraries: Vec<Library>,
    /// Evidence that a project publishes to an ecosystem.
    #[serde(default)]
    pub publish: Vec<Publish>,
    #[serde(default)]
    pub compose: Compose,
    #[serde(default)]
    pub testcontainers: Testcontainers,
}

/// A package ecosystem: how its package names compare, and the fact naming a place's package
/// manager of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EcosystemDecl {
    pub description: String,
    /// How docs and messages name it (default: its id).
    #[serde(default)]
    pub label: Option<String>,
    /// How its package names are normalised before they compare.
    #[serde(default)]
    pub names: Names,
    /// The fact (§5.4) whose value is a place's package manager of this ecosystem.
    #[serde(default)]
    pub manager: Option<String>,
    /// How an installed package says its name and version: the manifest found up from an
    /// executable's real path (an adapter's `packages` entry of this ecosystem gives the tool's
    /// version so, §16.3).
    #[serde(default)]
    pub installed: Option<Installed>,
    /// Its pack's code: what reads its manifests' entries and its locks (by name).
    #[serde(default)]
    pub code: Code,
}

/// An ecosystem's code (§5.3), by name: each a function of its pack's module in
/// `forge-ecosystems`. A local pack's ecosystem names only built-in code.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    /// What reads a manifest's entry (`dependencies[].read[].form`).
    #[serde(default)]
    pub forms: IndexMap<String, FormDecl>,
    /// What reads a lock file (`locks[].reader`): name → description.
    #[serde(default)]
    pub locks: IndexMap<String, String>,
    /// What readies a copy of an environment (`environment.base.prepare`): name → description.
    #[serde(default)]
    pub prepare: IndexMap<String, String>,
}

/// A manifest entry's form: what its value is (`shape`), for what reads manifests without its
/// code (the sections that list dependencies, the keys a check compares).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormDecl {
    pub description: String,
    pub shape: Shape,
}

/// What a form reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// A list of entries (a `*` key: lists).
    List,
    /// Name → specifier (a `*` key: tables).
    Table,
    /// The file's text.
    Text,
    /// The package manager pinned: the last found wins and counts as a dependency at its version.
    Pin,
}

/// An installed package's manifest: its file and the keys of its name and version.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub manifest: String,
    pub format: Format,
    pub name: String,
    pub version: String,
}

/// The generic name normalisers an ecosystem picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Names {
    /// Names compare as written.
    #[default]
    Exact,
    /// As written; `@scope/*` names any package of a scope (npm's scoped packages).
    Scoped,
    /// PEP 503: lowercase, each run of `-`, `_` and `.` one `-`.
    Pep503,
}

impl Names {
    /// The name as it compares.
    pub fn normalise(self, name: &str) -> String {
        match self {
            Names::Exact | Names::Scoped => name.to_string(),
            Names::Pep503 => {
                static RUN: LazyLock<regex::Regex> =
                    LazyLock::new(|| regex::Regex::new(r"[-_.]+").expect("regex"));
                RUN.replace_all(&name.to_lowercase(), "-").into_owned()
            }
        }
    }

    /// The prefix a wildcard name (`@scope/*`) stands for, when the normaliser has wildcards.
    pub fn scope(self, name: &str) -> Option<&str> {
        match self {
            Names::Scoped => name.strip_suffix('*').filter(|s| s.ends_with('/')),
            _ => None,
        }
    }
}

/// A fact's declaration: its value when no signal holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub description: String,
    pub otherwise: String,
}

/// Where a signal looks: the package's directory, the repository's root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    Package,
    Root,
}

fn package() -> Vec<At> {
    vec![At::Package]
}

/// A fact's value when one of its conditions holds (`any`; none: always), and every fact it
/// names (`facts`) has one of the values. `pinned`: the value is the package manager the
/// place's manifest pins, when it is one of the fact's values.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    pub rank: u32,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    /// Where its conditions look, in order.
    #[serde(default = "package", rename = "in")]
    pub in_: Vec<At>,
    #[serde(default)]
    pub facts: IndexMap<String, OneOrMany<String>>,
    #[serde(default)]
    pub any: Vec<Cond>,
    #[serde(skip)]
    pub file: String,
}

/// The kind of a value read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    String,
    List,
    Table,
    Null,
}

/// A condition on a place's files, or on this machine's environment. `file`: the file (one of
/// the files) exists, a directory when the name ends with `/`; with `toml`, `json` or `yaml`,
/// it parses and the dotted key is present (`""`: the document), of the kind `is` says; with
/// `regex`, its text matches. `files`: one of the package's own files matching these globs
/// (with `regex`: whose text matches). `declares`: the dependency source of that name declares
/// a dependency here. `pin`: the first place whose manifest pins this package manager pins a
/// version in the range `version`. `env`: the environment variable is set and not empty (with
/// `regex`: its value matches); `in` does not apply.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cond {
    #[serde(default)]
    pub file: Option<OneOrMany<String>>,
    #[serde(default)]
    pub toml: Option<String>,
    #[serde(default)]
    pub json: Option<String>,
    #[serde(default)]
    pub yaml: Option<String>,
    #[serde(default)]
    pub is: Option<Kind>,
    #[serde(default)]
    pub regex: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub declares: Option<String>,
    #[serde(default)]
    pub pin: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub env: Option<String>,
}

impl Cond {
    /// The files `file` names.
    pub fn file_names(&self) -> &[String] {
        self.file.as_ref().map_or(&[], OneOrMany::as_slice)
    }
}

/// A manifest's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Toml,
    Json,
    Text,
}

/// Where a package declares dependencies: the `files` (globs over its own files; a name
/// without wildcards is read from disk), each read entry by entry. Entries of one file: the
/// last wins. Across files and sources: the first wins, unless `replaces`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepSource {
    pub rank: u32,
    #[serde(default)]
    pub name: Option<String>,
    pub ecosystem: Ecosystem,
    pub files: OneOrMany<String>,
    pub format: Format,
    /// At the root, a file that does not parse is an error.
    #[serde(default)]
    pub strict: bool,
    #[serde(default)]
    pub replaces: bool,
    pub read: Vec<DepRead>,
    #[serde(skip)]
    pub file: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepRead {
    /// Dotted key (`*`: every entry); none: the whole file.
    #[serde(default)]
    pub key: Option<String>,
    /// One of the source's ecosystem's `code.forms`.
    pub form: String,
    /// Names left out (any case).
    #[serde(default)]
    pub skip: Vec<String>,
}

/// A lock file at the root, read by one of its ecosystem's `code.locks`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub rank: u32,
    pub ecosystem: Ecosystem,
    #[serde(rename = "lock")]
    pub path: String,
    pub reader: String,
    #[serde(skip)]
    pub file: String,
}

/// Workspace packages: directories holding one of `packages` matched by the `members` globs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspaces {
    #[serde(default)]
    pub packages: Vec<String>,
    /// Directory names a package is never under.
    #[serde(default)]
    pub skip: Vec<String>,
    #[serde(default)]
    pub members: Vec<Members>,
}

/// Globs read at a key of a root file (`!` before an exclusion); `exclude`: they all exclude;
/// `default`: the globs when the file parses and the key holds no list.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Members {
    pub file: String,
    #[serde(default)]
    pub toml: Option<String>,
    #[serde(default)]
    pub json: Option<String>,
    #[serde(default)]
    pub yaml: Option<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub default: Vec<String>,
}

/// A package is a library of `ecosystem` when its manifest `file` parses and `all` hold.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub ecosystem: Ecosystem,
    pub file: String,
    pub all: Vec<Test>,
}

/// A test on a manifest: `key` present (of kind `is`, equal to `equals`, with a string item
/// (`nonempty`), with a string item matching `item_matches`); `files`: one of the package's
/// own files matches; `published`: the project publishes to the library's ecosystem; `not`,
/// `any`, `all`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub is: Option<Kind>,
    #[serde(default)]
    pub equals: Option<serde_json::Value>,
    #[serde(default)]
    pub nonempty: bool,
    #[serde(default)]
    pub item_matches: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub published: bool,
    #[serde(default)]
    pub not: Option<Box<Test>>,
    #[serde(default)]
    pub any: Vec<Test>,
    #[serde(default)]
    pub all: Vec<Test>,
}

/// The project publishes to `ecosystem` when one of `files` exists, or the text of the `ci`
/// files (globs over the repository's files) matches `matches`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publish {
    pub ecosystem: Ecosystem,
    #[serde(default)]
    pub ci: Vec<String>,
    #[serde(default)]
    pub matches: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

/// Compose: the files Docker Compose reads by default, and the images that run beside an
/// application without being one of its dependencies.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compose {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub not_dependencies: Vec<Image>,
}

/// An image by name: its repository's last segment, or its whole repository; with `contains`,
/// only when the image reference contains that text.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Image {
    Name(String),
    Qualified {
        name: String,
        #[serde(default)]
        contains: Option<String>,
    },
}

impl Image {
    pub fn name(&self) -> &str {
        match self {
            Image::Name(n) | Image::Qualified { name: n, .. } => n,
        }
    }
    pub fn contains(&self) -> Option<&str> {
        match self {
            Image::Name(_) => None,
            Image::Qualified { contains, .. } => contains.as_deref(),
        }
    }
}

/// Testcontainers: its modules by the images they start, and the languages whose tests use it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Testcontainers {
    #[serde(default)]
    pub modules: IndexMap<String, Vec<Image>>,
    #[serde(default)]
    pub languages: Vec<TestLanguage>,
}

/// A language whose tests can use Testcontainers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestLanguage {
    pub language: String,
    /// How the advice names it (`JS/TS`).
    pub label: String,
    /// The package, as its registry names it, for the advice.
    pub package: String,
    /// The role of its test files.
    pub tests: String,
    /// The role of its test runners' setup files, also part of the suite.
    #[serde(default)]
    pub setup: Option<String>,
    pub ecosystem: Ecosystem,
    /// Dependency names (`@scope/*`: a scope's packages).
    pub declares: Vec<String>,
    /// An import of it in a source file's text.
    pub imports: String,
    /// `imports` is matched line by line.
    #[serde(default)]
    pub by_line: bool,
}

/// The facts' values: each declared fact's `otherwise` and its signals' values.
pub type FactValues = IndexMap<String, Vec<String>>;

impl Data {
    /// Reads an `ecosystem.yaml`.
    pub fn parse(text: &str, file: &str) -> Result<Data, String> {
        let parsed = crate::yaml::parse_strict(text).map_err(|e| e.to_string())?;
        let mut d: Data = serde_json::from_value(parsed.value).map_err(|e| e.to_string())?;
        for s in d.signals.values_mut().flatten() {
            s.file = file.to_string();
        }
        for s in &mut d.dependencies {
            s.file = file.to_string();
        }
        for l in &mut d.locks {
            l.file = file.to_string();
        }
        Ok(d)
    }

    /// Adds `other` (a later file). `local`: an entry with the rank of one already here
    /// replaces it, a fact declared again replaces its declaration, a Testcontainers language
    /// named again replaces it.
    pub fn merge(&mut self, other: Data, local: bool) {
        for (id, e) in other.ecosystems {
            self.ecosystems.insert(id, e);
        }
        for (name, f) in other.facts {
            self.facts.insert(name, f);
        }
        for (fact, signals) in other.signals {
            let mine = self.signals.entry(fact).or_default();
            for s in signals {
                match mine.iter_mut().find(|m| local && m.rank == s.rank) {
                    Some(m) => *m = s,
                    None => mine.push(s),
                }
            }
        }
        for s in other.dependencies {
            match self
                .dependencies
                .iter_mut()
                .find(|m| local && m.rank == s.rank && m.ecosystem == s.ecosystem)
            {
                Some(m) => *m = s,
                None => self.dependencies.push(s),
            }
        }
        for l in other.locks {
            match self
                .locks
                .iter_mut()
                .find(|m| local && m.rank == l.rank && m.ecosystem == l.ecosystem)
            {
                Some(m) => *m = l,
                None => self.locks.push(l),
            }
        }
        self.workspaces.packages.extend(other.workspaces.packages);
        self.workspaces.skip.extend(other.workspaces.skip);
        self.workspaces.members.extend(other.workspaces.members);
        self.libraries.extend(other.libraries);
        self.publish.extend(other.publish);
        self.compose.files.extend(other.compose.files);
        self.compose
            .not_dependencies
            .extend(other.compose.not_dependencies);
        for (kind, images) in other.testcontainers.modules {
            self.testcontainers
                .modules
                .entry(kind)
                .or_default()
                .extend(images);
        }
        for l in other.testcontainers.languages {
            match self
                .testcontainers
                .languages
                .iter_mut()
                .find(|m| m.language == l.language)
            {
                Some(m) if local => *m = l,
                _ => self.testcontainers.languages.push(l),
            }
        }
        self.order();
    }

    fn order(&mut self) {
        for s in self.signals.values_mut() {
            s.sort_by_key(|s| s.rank);
        }
        self.dependencies.sort_by_key(|s| s.rank);
        self.locks.sort_by_key(|l| l.rank);
    }

    /// The declared ecosystems' ids, in order.
    pub fn ecosystem_ids(&self) -> Vec<&str> {
        self.ecosystems.keys().map(String::as_str).collect()
    }

    /// How the ecosystem's package names compare (an undeclared one: as written).
    pub fn names(&self, eco: &str) -> Names {
        self.ecosystems
            .get(eco)
            .map(|e| e.names)
            .unwrap_or_default()
    }

    /// How docs and messages name the ecosystem.
    pub fn label<'a>(&'a self, eco: &'a str) -> &'a str {
        self.ecosystems
            .get(eco)
            .and_then(|e| e.label.as_deref())
            .unwrap_or(eco)
    }

    /// How an installed package of the ecosystem says its name and version.
    pub fn installed(&self, eco: &str) -> Option<&Installed> {
        self.ecosystems.get(eco)?.installed.as_ref()
    }

    /// The fact naming a place's package manager of the ecosystem.
    pub fn manager_fact(&self, eco: &str) -> Option<&str> {
        self.ecosystems.get(eco)?.manager.as_deref()
    }

    /// Each declared fact's values: its `otherwise`, then its signals' values.
    pub fn fact_values(&self) -> FactValues {
        let mut out = FactValues::new();
        for (name, f) in &self.facts {
            let mut values = vec![f.otherwise.clone()];
            for s in self.signals.get(name).into_iter().flatten() {
                if let Some(v) = &s.value
                    && !values.contains(v)
                {
                    values.push(v.clone());
                }
            }
            out.insert(name.clone(), values);
        }
        out
    }

    /// The shape of a form of the ecosystem (None: it declares no such form).
    pub fn shape(&self, eco: &str, form: &str) -> Option<Shape> {
        Some(self.ecosystems.get(eco)?.code.forms.get(form)?.shape)
    }

    /// The keys of `file` (a manifest's name: `package.json`) whose forms read `shape`
    /// (`table` in package.json: dependencies, devDependencies, …), in the sources' order.
    pub fn dependency_keys(&self, file: &str, shape: Shape) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in self
            .dependencies
            .iter()
            .filter(|s| s.files.as_slice().iter().any(|f| f == file))
        {
            for r in s
                .read
                .iter()
                .filter(|r| self.shape(s.ecosystem.as_str(), &r.form) == Some(shape))
            {
                if let Some(k) = &r.key
                    && !out.contains(k)
                {
                    out.push(k.clone());
                }
            }
        }
        out
    }

    /// The source named `name`, if any (`declares`).
    pub fn dependency_source(&self, name: &str) -> Option<&DepSource> {
        self.dependencies
            .iter()
            .find(|s| s.name.as_deref() == Some(name))
    }

    /// What the merged data must hold: signals of declared facts, each with a value or
    /// `pinned`, naming earlier facts and their values; ranks unique; known lock readers;
    /// regular expressions that compile.
    pub fn check(&self) -> Result<(), String> {
        let values = self.fact_values();
        let order: Vec<&String> = self.facts.keys().collect();
        let re = |r: &str, at: &str| {
            regex::Regex::new(r)
                .map(|_| ())
                .map_err(|e| format!("{at}: regex {r:?}: {e}"))
        };
        for (fact, signals) in &self.signals {
            let Some(pos) = order.iter().position(|f| *f == fact) else {
                return Err(format!(
                    "{}: signals of undeclared fact {fact}",
                    signals.first().map(|s| s.file.as_str()).unwrap_or("")
                ));
            };
            let mut ranks = BTreeSet::new();
            for s in signals {
                let at = format!("{}: {fact} rank {}", s.file, s.rank);
                if !ranks.insert(s.rank) {
                    return Err(format!("{at}: another signal of {fact} has this rank"));
                }
                if s.value.is_some() == s.pinned {
                    return Err(format!("{at}: a signal has a value or is pinned"));
                }
                if s.in_.is_empty() {
                    return Err(format!("{at}: `in` is empty"));
                }
                for (name, want) in &s.facts {
                    let earlier = order[..pos].contains(&name);
                    let Some(vs) = values.get(name).filter(|_| earlier) else {
                        return Err(format!(
                            "{at}: names fact {name}, not declared before {fact}"
                        ));
                    };
                    if let Some(v) = want.as_slice().iter().find(|v| !vs.contains(v)) {
                        return Err(format!("{at}: fact {name} has no value {v:?}"));
                    }
                }
                for c in &s.any {
                    if let Some(r) = &c.regex {
                        re(r, &at)?;
                    }
                    if let Some(d) = &c.declares
                        && self.dependency_source(d).is_none()
                    {
                        return Err(format!("{at}: declares names no dependency source {d:?}"));
                    }
                    if c.file.is_none()
                        && c.files.is_empty()
                        && c.declares.is_none()
                        && c.pin.is_none()
                        && c.env.is_none()
                    {
                        return Err(format!(
                            "{at}: a condition names a file, files, declares, pin or env"
                        ));
                    }
                }
            }
        }
        for (id, e) in &self.ecosystems {
            if let Some(m) = &e.manager
                && !self.facts.contains_key(m)
            {
                return Err(format!("ecosystem {id}: manager names undeclared fact {m}"));
            }
        }
        let used = self
            .dependencies
            .iter()
            .map(|s| (&s.ecosystem, s.file.as_str()))
            .chain(self.locks.iter().map(|l| (&l.ecosystem, l.file.as_str())))
            .chain(self.libraries.iter().map(|l| (&l.ecosystem, "libraries")))
            .chain(self.publish.iter().map(|p| (&p.ecosystem, "publish")))
            .chain(
                self.testcontainers
                    .languages
                    .iter()
                    .map(|l| (&l.ecosystem, "testcontainers")),
            );
        for (eco, at) in used {
            if !self.ecosystems.contains_key(eco.as_str()) {
                return Err(format!(
                    "{at}: ecosystem {eco} is not declared (ecosystems: {})",
                    self.ecosystem_ids().join(", ")
                ));
            }
        }
        for eco in self.ecosystems.keys() {
            let mut ranks = BTreeSet::new();
            for s in self
                .dependencies
                .iter()
                .filter(|s| s.ecosystem == eco.as_str())
            {
                if !ranks.insert(s.rank) {
                    return Err(format!(
                        "{}: another {eco} dependency source has rank {}",
                        s.file, s.rank
                    ));
                }
            }
            let mut ranks = BTreeSet::new();
            for l in self.locks.iter().filter(|l| l.ecosystem == eco.as_str()) {
                if !ranks.insert(l.rank) {
                    return Err(format!(
                        "{}: another {eco} lock has rank {}",
                        l.file, l.rank
                    ));
                }
                let readers = &self.ecosystems[eco.as_str()].code.locks;
                if !readers.contains_key(&l.reader) {
                    return Err(format!(
                        "{}: {}: reader {:?} is not one of {eco}'s (code.locks: {})",
                        l.file,
                        l.path,
                        l.reader,
                        readers.keys().cloned().collect::<Vec<_>>().join(", ")
                    ));
                }
            }
        }
        for s in &self.dependencies {
            let forms = &self.ecosystems[s.ecosystem.as_str()].code.forms;
            for r in &s.read {
                if !forms.contains_key(&r.form) {
                    return Err(format!(
                        "{}: dependency source of rank {}: form {:?} is not one of {}'s (code.forms: {})",
                        s.file,
                        s.rank,
                        r.form,
                        s.ecosystem,
                        forms.keys().cloned().collect::<Vec<_>>().join(", ")
                    ));
                }
            }
        }
        for (id, e) in &self.ecosystems {
            let named = e
                .code
                .forms
                .keys()
                .map(|n| ("forms", n))
                .chain(e.code.locks.keys().map(|n| ("locks", n)))
                .chain(e.code.prepare.keys().map(|n| ("prepare", n)));
            for (kind, name) in named {
                if find_code(kind, name).is_none() {
                    return Err(format!(
                        "ecosystem {id}: code.{kind} names {name}, which no built-in pack's code is (§5.3)"
                    ));
                }
            }
        }
        for p in &self.publish {
            if let Some(m) = &p.matches {
                re(m, "publish")?;
            }
        }
        for l in &self.libraries {
            fn walk(t: &Test, f: &dyn Fn(&str) -> Result<(), String>) -> Result<(), String> {
                if let Some(r) = &t.item_matches {
                    f(r)?;
                }
                for x in t.not.iter().map(AsRef::as_ref).chain(&t.any).chain(&t.all) {
                    walk(x, f)?;
                }
                Ok(())
            }
            for t in &l.all {
                walk(t, &|r| re(r, "libraries"))?;
            }
        }
        for l in &self.testcontainers.languages {
            re(&l.imports, &format!("testcontainers {}", l.language))?;
        }
        Ok(())
    }
}

fn parse_files<'a>(
    files: impl IntoIterator<Item = (String, Cow<'a, [u8]>)>,
    local: bool,
    base: Option<Data>,
) -> Result<Data, LoadError> {
    let mut data = base.unwrap_or_default();
    for (path, bytes) in files {
        let err = |message: String| LoadError {
            file: path.clone(),
            kind: ErrorKind::Schema,
            message,
        };
        let text = std::str::from_utf8(&bytes).map_err(|_| err("not UTF-8".into()))?;
        let d =
            Data::parse(text, &path).map_err(|e| err(format!("invalid ecosystem data: {e}")))?;
        data.merge(d, local);
    }
    data.check().map_err(|message| LoadError {
        file: FILE.into(),
        kind: ErrorKind::Schema,
        message,
    })?;
    Ok(data)
}

/// The built-in packs' ecosystem data, merged in path order.
pub fn builtin() -> &'static Data {
    static BUILTIN: LazyLock<Data> = LazyLock::new(|| {
        let files = crate::builtin_data_files(FILE)
            .into_iter()
            .map(|(p, b)| (format!("packs/{p}"), Cow::Borrowed(b)));
        parse_files(files, false, None).expect("the built-in ecosystem data loads")
    });
    &BUILTIN
}

/// The local packs' `ecosystem.yaml` files, by path below the repository.
fn local_files(repo: &Path) -> Vec<String> {
    let tree = Disk(repo.join(crate::LOCAL_PACKS_DIR));
    let mut out = Vec::new();
    fn visit(tree: &dyn Tree, dir: &str, out: &mut Vec<String>) {
        let f = join(dir, FILE);
        if matches!(tree.read(&f), Ok(Some(_))) {
            out.push(f);
        }
        for (name, is_dir) in tree.list(dir).unwrap_or_default() {
            let sub = join(dir, &name);
            if is_dir
                && !crate::loader::RESERVED.contains(&name.as_str())
                && matches!(tree.read(&join(&sub, "pack.yaml")), Ok(Some(_)))
            {
                visit(tree, &sub, out);
            }
        }
    }
    for (name, is_dir) in tree.list("").unwrap_or_default() {
        if is_dir && matches!(tree.read(&join(&name, "pack.yaml")), Ok(Some(_))) {
            visit(&tree, &name, &mut out);
        }
    }
    out.into_iter()
        .map(|f| format!("{}/{f}", crate::LOCAL_PACKS_DIR))
        .collect()
}

/// The ecosystem data of `repo`: the built-in packs', then its local packs' (whose entries
/// replace built-in ones of the same rank).
pub fn of(repo: &Path) -> Result<Cow<'static, Data>, LoadError> {
    let files = local_files(repo);
    if files.is_empty() {
        return Ok(Cow::Borrowed(builtin()));
    }
    let mut read = Vec::new();
    for f in files {
        let bytes = std::fs::read(repo.join(&f)).map_err(|e| LoadError {
            file: f.clone(),
            kind: ErrorKind::Io,
            message: e.to_string(),
        })?;
        read.push((f, Cow::Owned(bytes)));
    }
    parse_files(read, true, Some(builtin().clone())).map(Cow::Owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_data_loads_and_declares_the_package_manager_facts() {
        let v = builtin().fact_values();
        assert_eq!(
            v["python.pm"],
            ["none", "uv", "poetry", "pdm", "pipenv", "pyproject", "pip"]
        );
        assert_eq!(v["js.pm"], ["none", "bun", "pnpm", "yarn", "npm"]);
        assert_eq!(v["js.yarn"], ["none", "berry", "classic"]);
        assert_eq!(v["python.requirements"], ["none", "unpinned", "pinned"]);
    }

    #[test]
    fn ranks_are_unique_and_a_local_entry_replaces_one() {
        let mut d = builtin().clone();
        let dup = Data::parse(
            "signals:\n  python.pm:\n    - {rank: 10, value: pip, any: [{file: x.txt}]}\n",
            "x",
        )
        .unwrap();
        let mut shared = d.clone();
        shared.merge(dup.clone(), false);
        assert!(shared.check().unwrap_err().contains("has this rank"));
        d.merge(dup, true);
        d.check().unwrap();
        let first = &d.signals["python.pm"][0];
        assert_eq!((first.rank, first.value.as_deref()), (10, Some("pip")));
    }
}

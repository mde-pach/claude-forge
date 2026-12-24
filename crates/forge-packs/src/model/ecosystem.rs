//! The merged `ecosystem.yaml`s of every loaded pack (spec 03): ecosystems, facts and their ranked signals,
//! dependency sources, locks, tool runs, workspaces, libraries, publishing evidence and languages.

use std::collections::BTreeMap;

use forge_core::glob::Glob;
use forge_core::template::Template;
use serde::{Deserialize, Serialize};

use crate::ids::{EcosystemId, FactName, LanguageId, PackId, SourceName, ToolId};
use crate::issues::FileRef;
use crate::model::code::{CodeRef, FormShape, kind};
use crate::model::condition::{Condition, EvalTime, Plan, Run};
use crate::model::environment::{Environment, Installed, LaunchHole, Otherwise, Way};
use crate::model::values::Globs;
use crate::model::workspace::Members;

/// An ecosystem (spec 03).
#[derive(Debug, Clone)]
pub struct Ecosystem {
    /// Its id.
    pub id: EcosystemId,
    /// The pack that declares it.
    pub pack: PackId,
    /// One line: what it is.
    pub description: String,
    /// Its label; the id when absent.
    pub label: String,
    /// The code normalising its package names.
    pub names: Option<CodeRef<kind::Names>>,
    /// The code listing an installed distribution's modules.
    pub modules: Option<CodeRef<kind::Modules>>,
    /// Import names per package where they differ from the package's name.
    pub import_names: BTreeMap<String, Vec<String>>,
    /// The fact naming its package manager.
    pub manager: Option<FactName>,
    /// How an installed package's manifest is read.
    pub installed: Option<Installed>,
    /// The project's installed environment.
    pub environment: Option<Environment>,
    /// What installs a rule test project's packages.
    pub install: Option<crate::model::environment::Install>,
    /// The `prepare` code of its environment's base.
    pub prepare: Option<CodeRef<kind::Prepare>>,
    /// The `probe` code of its environment (03.69).
    pub probe: Option<CodeRef<kind::Probe>>,
    /// The code writing the manifest that declares a rule test project's packages (`tests.deps`, 04.83).
    pub write_deps: Option<CodeRef<kind::WriteDeps>>,
}

/// A fact (spec 03): a name with a value per unit, from ranked signals.
#[derive(Debug, Clone)]
pub struct Fact {
    /// Its name.
    pub name: FactName,
    /// The pack that declares it.
    pub pack: PackId,
    /// One line: what it says.
    pub description: String,
    /// Its value when no signal holds.
    pub otherwise: String,
    /// `Plan` for a repo fact, `Run` for a machine fact (a signal reads the machine, or names a machine fact).
    pub time: EvalTime,
    /// Its signals, by rank.
    pub signals: Vec<Signal>,
}

impl Fact {
    /// Every value it can take: its `otherwise` and each signal's value (03.8). A `source` signal adds none.
    pub fn values(&self) -> Vec<&str> {
        let mut out = vec![self.otherwise.as_str()];
        for s in &self.signals {
            if let SignalValue::Value(v) = &s.value
                && !out.contains(&v.as_str())
            {
                out.push(v);
            }
        }
        out
    }
}

/// What a signal gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalValue {
    /// This value.
    Value(String),
    /// The first package the named dependency source declares that is one of the fact's values (03.36).
    Source(SourceName),
}

/// A ranked signal of a fact.
#[derive(Debug, Clone)]
pub struct Signal {
    /// Its rank.
    pub rank: u32,
    /// What it gives.
    pub value: SignalValue,
    /// Where it holds (run site: may read the machine; may name facts).
    pub when: Condition<Run>,
    /// Where the unit's manifests are looked for (`in`).
    pub places: crate::model::values::Places,
    /// The file that declared it.
    pub file: FileRef,
}

/// One key of a dependency source and the form reading it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepRead {
    /// The key path; `None`: the file as a whole (a text form).
    pub key: Option<forge_core::keypath::KeyPath>,
    /// The form.
    pub form: CodeRef<kind::Form>,
    /// The shape of what the form reads.
    pub shape: FormShape,
    /// Names skipped.
    pub skip: Vec<String>,
}

/// A dependency source (spec 03).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepSource {
    /// Its rank.
    pub rank: u32,
    /// Its name, which `declares` atoms use.
    pub name: Option<SourceName>,
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The code normalising the names it reads: its ecosystem's `names`.
    pub names: Option<CodeRef<kind::Names>>,
    /// The manifest files: a literal path is read where it is, a glob matched against the unit's files.
    pub files: Vec<Glob>,
    /// How they parse.
    pub format: crate::model::values::DataFormat,
    /// Whether its unparsable manifest at the root unit stops planning (03.28); else it is skipped.
    pub strict: bool,
    /// Whether its declaration of a name replaces an earlier source's (03.24); else the first stays.
    pub replaces: bool,
    /// What it reads.
    pub read: Vec<DepRead>,
}

/// A lock file (spec 03).
#[derive(Debug, Clone)]
pub struct Lock {
    /// Its rank.
    pub rank: u32,
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The value of the ecosystem's manager fact that writes it.
    pub manager: String,
    /// The file name at the project root.
    pub lock: String,
    /// Whether it is the one its manager creates where there is none.
    pub creates: bool,
    /// The manifest it derives from, a file name.
    pub manifest: String,
    /// Its reader; without one no version is read from it.
    pub reader: Option<CodeRef<kind::LockReader>>,
}

/// How one package manager's environment is found and its tools run (spec 03 `environments`, 03.66).
#[derive(Debug, Clone)]
pub struct EnvEntry {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The value of the ecosystem's manager fact it is for.
    pub manager: String,
    /// Where it applies: judged in the unit and the units above it.
    pub when: Condition<Run>,
    /// Its ways, in order.
    pub find: Vec<Way>,
    /// When none finds one.
    pub otherwise: Otherwise,
    /// How the unit's project tools run, instead of from the environment's `bin` (06.18).
    pub launch: Option<Vec<Template<LaunchHole>>>,
    /// The runtime `launch` runs tools on (06.21).
    pub runtime: Option<String>,
}

/// A library entry (spec 03.37).
#[derive(Debug, Clone)]
pub struct Library {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The manifest.
    pub file: String,
    /// Where it holds (plan time, no `packs`, `roles`, `facts`).
    pub when: Condition<Plan>,
}

/// Publishing evidence (spec 03.38).
#[derive(Debug, Clone)]
pub struct Publish {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The CI files read.
    pub ci: Globs,
    /// The pattern a CI line matches.
    pub matches: crate::model::values::Pattern,
    /// Files whose presence is evidence.
    pub files: Vec<String>,
}

/// A language (spec 03).
#[derive(Debug, Clone)]
pub struct Language {
    /// Its name.
    pub id: LanguageId,
    /// The pack that declares it.
    pub pack: PackId,
    /// One line.
    pub description: String,
    /// The files of the language.
    pub files: Globs,
    /// What starts a line that is only a comment (03.58).
    pub comments: Vec<String>,
    /// The grammar parsing it, known to this Forge.
    pub grammar: Option<String>,
    /// The extensions the grammar parses.
    pub parses: Vec<String>,
    /// The example path of a test case's text.
    pub example: Option<String>,
    /// Its ecosystem.
    pub ecosystem: Option<EcosystemId>,
    /// The tool serving its types.
    pub types: Option<ToolId>,
}

/// Every ecosystem declaration of every loaded pack, merged.
#[derive(Debug, Clone, Default)]
pub struct EcosystemIndex {
    /// Ecosystems, by id.
    pub ecosystems: BTreeMap<EcosystemId, Ecosystem>,
    /// Facts, by name.
    pub facts: BTreeMap<FactName, Fact>,
    /// Dependency sources, by rank.
    pub dependencies: Vec<DepSource>,
    /// Locks, by rank.
    pub locks: Vec<Lock>,
    /// Environment entries, in load order.
    pub environments: Vec<EnvEntry>,
    /// Manifest names marking a workspace package.
    pub workspace_packages: Vec<String>,
    /// Directory names never units.
    pub workspace_skip: Vec<String>,
    /// Workspace declarations.
    pub workspace_members: Vec<Members>,
    /// Library entries.
    pub libraries: Vec<Library>,
    /// Publishing evidence.
    pub publish: Vec<Publish>,
    /// Languages, by name.
    pub languages: BTreeMap<LanguageId, Language>,
}

impl EcosystemIndex {
    /// The languages of the file at `path` (03.39: every language whose `files` globs take its name), the most
    /// specific first: the one whose `parses` lists its extension (03.40), then the narrower `files` lists (`.tsx`
    /// is `tsx` before `typescript`), then by name. A caller needing one language takes the first that serves it.
    pub fn languages_of(&self, path: &str) -> Vec<&Language> {
        most_specific(self.languages.values(), |l| (&l.files, &l.parses), path)
    }

    /// What starts a line of the file at `path` that is only a comment, as the first of its languages that says it has
    /// it (03.58); none when none does.
    pub fn comment_prefixes(&self, path: &str) -> &[String] {
        let mut said = self.languages_of(path).into_iter().map(|l| l.comments.as_slice());
        said.find(|c| !c.is_empty()).unwrap_or_default()
    }

    /// The locks `manager` writes, in rank order.
    pub fn locks_of<'a>(&'a self, manager: &'a str) -> impl Iterator<Item = &'a Lock> + Clone {
        self.locks.iter().filter(move |l| l.manager == manager)
    }
}

/// Those of `languages`, in name order, whose `files` take the name of `path`, the most specific first
/// ([`EcosystemIndex::languages_of`]); `of` gives a language's `files` and `parses`.
pub(crate) fn most_specific<'l, L>(
    languages: impl Iterator<Item = &'l L>,
    of: impl Fn(&'l L) -> (&'l Globs, &'l [String]),
    path: &str,
) -> Vec<&'l L> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e);
    let mut found: Vec<&L> = languages.filter(|l| of(l).0.is_match(name)).collect();
    found.sort_by_key(|l| {
        let (files, parses) = of(l);
        (!ext.is_some_and(|e| parses.iter().any(|p| p == e)), files.entries().len())
    });
    found
}

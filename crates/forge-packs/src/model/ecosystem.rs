//! The merged `ecosystem.yaml`s of every loaded pack (spec 03): ecosystems, facts and their ranked signals,
//! dependency sources, locks, tool runs, workspaces, libraries, publishing evidence and languages.

use std::collections::BTreeMap;

use crate::ids::{EcosystemId, FactName, LanguageId, PackId, SourceName, ToolId};
use crate::issues::FileRef;
use crate::model::Section;
use crate::model::code::{CodeRef, FormShape, kind};
use crate::model::condition::{Condition, EvalTime, Plan, Run};
use crate::model::values::Globs;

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
    /// How an installed package's manifest is read; its environment; how to run pinned and install, as
    /// validated (`installed`, `environment`, `run_pinned`, `install`).
    pub spec: Section,
    /// The `prepare` code of its environment's base.
    pub prepare: Option<CodeRef<kind::Prepare>>,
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
    /// Every value it can take: its `otherwise` and each signal's value (03.8). A `pinned` signal adds none.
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
    /// The package manager the unit's manifests pin, when it is one of the fact's values (03.36).
    Pinned,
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

/// How a dependency source's file parses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ManifestFormat {
    /// TOML.
    Toml,
    /// JSON.
    Json,
    /// Text, read by the form.
    Text,
}

/// Whether a source's unparsable manifest at the root unit stops planning (03.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Strictness {
    /// Skipped.
    Lenient,
    /// An error.
    Strict,
}

/// Whether a later source's declaration of a name replaces an earlier source's (03.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Precedence {
    /// The first source's stays.
    First,
    /// This source's replaces.
    Replaces,
}

/// One key of a dependency source and the form reading it.
#[derive(Debug, Clone)]
pub struct DepRead {
    /// The key path; `None`: the file as a whole (a text form).
    pub key: Option<String>,
    /// The form.
    pub form: CodeRef<kind::Form>,
    /// The shape of what the form reads.
    pub shape: FormShape,
    /// Names skipped.
    pub skip: Vec<String>,
}

/// A dependency source (spec 03).
#[derive(Debug, Clone)]
pub struct DepSource {
    /// Its rank.
    pub rank: u32,
    /// Its name, which `declares` atoms use.
    pub name: Option<SourceName>,
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The manifest files.
    pub files: Vec<String>,
    /// How they parse.
    pub format: ManifestFormat,
    /// Whether it is strict.
    pub strict: Strictness,
    /// Its precedence.
    pub precedence: Precedence,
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
    /// The file name at the project root.
    pub lock: String,
    /// Its reader.
    pub reader: CodeRef<kind::LockReader>,
}

/// A way to run an ecosystem's tools (spec 03 `tool_runs`).
#[derive(Debug, Clone)]
pub struct ToolRun {
    /// Its rank.
    pub rank: u32,
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The lock, manager, alone and declared fields, as validated.
    pub spec: Section,
    /// The command words; empty: the lock's environment runs the tool directly.
    pub run: Vec<String>,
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
    /// The grammar parsing it, known to this Forge.
    pub grammar: Option<String>,
    /// The extensions the grammar parses.
    pub parses: Vec<String>,
    /// The example path of a test case's text.
    pub example: Option<String>,
    /// Its ecosystem.
    pub ecosystem: Option<EcosystemId>,
    /// How module names map to files, as validated.
    pub modules: Section,
    /// The tool serving its types, and the edits that restart it.
    pub types: Option<(ToolId, Vec<String>)>,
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
    /// Tool runs, by rank.
    pub tool_runs: Vec<ToolRun>,
    /// Manifest names marking a workspace package.
    pub workspace_packages: Vec<String>,
    /// Directory names never units.
    pub workspace_skip: Vec<String>,
    /// Workspace declarations, as validated.
    pub workspace_members: Vec<Section>,
    /// Library entries.
    pub libraries: Vec<Library>,
    /// Publishing evidence.
    pub publish: Vec<Publish>,
    /// Languages, by name.
    pub languages: BTreeMap<LanguageId, Language>,
}

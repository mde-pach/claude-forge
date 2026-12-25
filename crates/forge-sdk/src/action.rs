//! The contract of engine functions and pack extensions of kind `check` (spec 08, "The contract with engine
//! functions and pack extensions"): one [`ActionRequest`] in, one [`ActionResponse`] out, values of these types
//! (08.56). No environment variable, marker file or stdout text passes between Forge and the code.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::ids::RuleId;
use forge_core::keypath::Segments;
pub use forge_core::output::{NextBy, Note, NoteKind, NoteSubject, Severity};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use forge_packs::model::code::Reads;
use forge_packs::model::package::PackageOf;
use forge_packs::model::tool_config::{Location as ConfigLocation, Within};
use forge_packs::model::values::DataFormat;

use crate::data::DataSet;
use crate::error::{SdkError, Slot};
use crate::ports::Ports;

/// A `check`'s code: the request, the ports → the response. It never panics on its inputs and never fails a run by
/// its own failure (08.60): it answers a skip or a `forge-failure` note.
///
/// Its type says what it reads (08.28): one that reads only the change is given it, and is not called without one.
#[derive(Clone, Copy)]
pub enum CheckFn {
    /// Reads the tree the run judges.
    Tree(fn(&ActionRequest, &Ports<'_>) -> ActionResponse),
    /// Reads what the change does.
    Change(fn(&ActionRequest, &Change, &Ports<'_>) -> ActionResponse),
}

impl CheckFn {
    /// What it reads.
    pub fn reads(&self) -> Reads {
        match self {
            CheckFn::Tree(_) => Reads::Tree,
            CheckFn::Change(_) => Reads::Change,
        }
    }

    /// Its answer to `request`.
    pub fn call(&self, request: &ActionRequest, ports: &Ports<'_>) -> ActionResponse {
        match self {
            CheckFn::Tree(check) => check(request, ports),
            CheckFn::Change(check) => match &request.change {
                Coverage::Change(change) => check(request, change, ports),
                Coverage::Whole => ActionResponse::without_change(),
            },
        }
    }
}

/// The rule whose action this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRef {
    /// Its id.
    pub id: RuleId,
    /// Its description.
    pub description: String,
    /// Its severity.
    pub severity: Severity,
}

/// Where an after-edit run's files are (spec 08 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Area {
    /// Files of the repository.
    Repo,
    /// Files the agent wrote outside the repository.
    Outside,
    /// Files in the session's scratch directories.
    Scratch,
}

/// What the run is started for (spec 08 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Trigger {
    /// A file tool changed files.
    AfterEdit {
        /// Where the files are.
        area: Area,
    },
    /// The agent stops.
    TurnEnd,
    /// The commit check.
    Commit,
    /// CI on a branch against a reference.
    PullRequest,
    /// The whole project.
    FullReport,
}

/// What a change is compared with (spec 08 Definitions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Base {
    /// The turn snapshot.
    Turn,
    /// HEAD.
    Head {
        /// The commit.
        rev: String,
    },
    /// The merge base of a reference and HEAD.
    MergeBase {
        /// The reference.
        reference: String,
        /// The commit.
        rev: String,
    },
    /// The merge base of HEAD with the default branch.
    BranchStart {
        /// The commit.
        rev: String,
    },
    /// The previous copies of files outside the repository (chapter 09).
    Previous,
    /// No commit yet.
    None,
}

impl Base {
    /// How notes name it.
    pub fn label(&self) -> String {
        let short = |rev: &str| rev.get(..12).unwrap_or(rev).to_owned();
        match self {
            Base::Turn => "the start of the turn".to_owned(),
            Base::Head { rev } => format!("HEAD ({})", short(rev)),
            Base::MergeBase { reference, rev } => format!("the merge base with {reference} ({})", short(rev)),
            Base::BranchStart { rev } => format!("the branch's start ({})", short(rev)),
            Base::Previous => "the previous copy".to_owned(),
            Base::None => "nothing (no commit yet)".to_owned(),
        }
    }
}

/// A range of lines, both ends included, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRange(pub u32, pub u32);

/// The paths that differ from the base (spec 08 Definitions): the run's change, repository-relative, and as a
/// request gives it to pack code, relative to the unit ([`Change::in_unit`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// What the change is compared with.
    pub base: Base,
    /// Every changed path.
    pub changed: BTreeSet<String>,
    /// The changed paths still there.
    pub existing: BTreeSet<String>,
    /// The changed paths the base has.
    pub in_base: BTreeSet<String>,
    /// The paths whose contents cannot be compared (08.11). One in `changed`: its content at the base is unknown, so the
    /// base copy is the content now (empty for a deleted one) and no line is added; nothing in it is found to be the
    /// change's. One that is not: a file is there that cannot be read, so it is not judged.
    pub unknown: BTreeSet<String>,
    /// Each existing changed file's added lines (08.12).
    pub added: BTreeMap<String, Vec<LineRange>>,
    /// A directory holding each changed file's base copy, at its path (an absolute path without its leading `/`).
    pub base_copies: PathBuf,
}

impl Change {
    /// Where the base copy of `path` is kept, whether or not the base has one.
    pub fn copy_place(&self, path: &str) -> PathBuf {
        self.base_copies.join(path.trim_start_matches('/'))
    }

    /// Where the base copy of `path` is, when the base has it.
    pub fn base_copy(&self, path: &str) -> Option<PathBuf> {
        self.in_base.contains(path).then(|| self.copy_place(path))
    }

    /// Whether the change holds `path`.
    pub fn is_changed(&self, path: &str) -> bool {
        self.changed.contains(path)
    }

    /// The text of `path` at the base, its bytes read lossily: a changed file's base copy (`None` when the base lacks
    /// it; a symbolic link's is its link text, 08.70), any other file as it is under `root`, the directory the paths are relative to.
    pub fn text_at_base(&self, root: &Path, path: &str) -> Option<String> {
        if self.is_changed(path) {
            return forge_core::fs::Content::read(&self.base_copy(path)?).text();
        }
        forge_core::fs::read_lossy(&root.join(path))
    }

    /// The text of `path` now, under `root`, as its base text is read ([`Change::text_at_base`]): a changed symbolic
    /// link's is its link text (08.70).
    pub fn text_now(&self, root: &Path, path: &str) -> Option<String> {
        let at = root.join(path);
        if self.is_changed(path) { forge_core::fs::Content::read(&at).text() } else { forge_core::fs::read_lossy(&at) }
    }

    /// Whether the base had `path`: a changed path the base has, any other file that is there under `root`.
    pub fn existed(&self, root: &Path, path: &str) -> bool {
        if self.is_changed(path) { self.in_base.contains(path) } else { root.join(path).is_file() }
    }

    /// Whether the change created `path`: changed, not in the base, there now.
    pub fn created(&self, path: &str) -> bool {
        self.existing.contains(path) && !self.in_base.contains(path)
    }

    /// The changed paths deleted.
    pub fn deleted(&self) -> impl Iterator<Item = &String> {
        self.changed.iter().filter(|p| !self.existing.contains(*p))
    }

    /// The change as the unit at `dir` reads it: what it changed in the unit's directory, every path relative to it,
    /// and the base copies there.
    pub fn in_unit(&self, dir: &str) -> Change {
        let rel = |p: &String| forge_core::relpath::within(dir, p).map(str::to_owned);
        let all = |paths: &BTreeSet<String>| paths.iter().filter_map(rel).collect();
        Change {
            base: self.base.clone(),
            changed: all(&self.changed),
            existing: all(&self.existing),
            in_base: all(&self.in_base),
            unknown: all(&self.unknown),
            added: self.added.iter().filter_map(|(p, r)| Some((rel(p)?, r.clone()))).collect(),
            base_copies: self.base_copies.join(dir),
        }
    }

    /// Whether `line` (from 1) of `path` is one the change added (08.12).
    pub fn is_added(&self, path: &str, line: u32) -> bool {
        self.added.get(path).is_some_and(|r| r.iter().any(|LineRange(a, b)| *a <= line && line <= *b))
    }
}

/// What the run judges: the whole project or a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coverage {
    /// The whole project, no base.
    Whole,
    /// A change against its base.
    Change(Change),
}

/// A declared tool as the run's tool table resolved it (chapter 06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolSlot {
    /// It runs as this command line.
    Resolved(ResolvedTool),
    /// It cannot run here: the tool table's note (06.29), the one the rule's own tool would give.
    Unavailable {
        /// Its note.
        note: Note,
    },
}

/// A resolved tool: the command line that runs it, and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTool {
    /// The program.
    pub program: PathBuf,
    /// The arguments before the operation's own.
    pub args: Vec<String>,
    /// The resolved version: none for a tool Forge only finds (a tool file without `versions`).
    pub version: Option<String>,
}

/// A place a tool reads its settings from: one of its tool file's `config.files` (06.56).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPlace {
    /// The file name, relative to the directory searched.
    pub file: String,
    /// The file's format; `None` for a module.
    pub format: Option<DataFormat>,
    /// The table of a shared file (a key path), read in its format.
    pub table: Option<Segments>,
    /// The INI section of a shared file.
    pub section: Option<String>,
    /// Whether the file is the tool's even without its table or section.
    pub always: bool,
}

impl ConfigPlace {
    /// The place a tool file's location names.
    pub fn of(location: &ConfigLocation) -> ConfigPlace {
        let (table, section) = match &location.within {
            Within::File => (None, None),
            Within::Table(t) => (Some(t.clone()), None),
            Within::Section(s) => (None, Some(s.clone())),
        };
        ConfigPlace { file: location.file.clone(), format: location.format, table, section, always: location.always }
    }

    /// The settings `text`, this place's file, holds here: the table's value read in the file's format, the section's
    /// keys, the whole file's text as a string; `Ok(None)` when the part is not there, `Err` when the file does not
    /// parse.
    pub fn read(&self, text: &str) -> Result<Option<Value>, String> {
        if let Some(section) = &self.section {
            DataFormat::Ini.settings(text, Some(&Segments::new([section])))
        } else if let Some(table) = &self.table {
            let format = self.format.ok_or_else(|| format!("{} has no format", self.file))?;
            Ok(format.settings(text, Some(table))?.filter(Value::is_object))
        } else {
            Ok(Some(Value::String(text.to_owned())))
        }
    }
}

/// Whether the call may download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Downloads {
    /// Downloads are allowed.
    Allowed,
    /// Nothing is downloaded.
    Forbidden,
}

/// What every request to pack code holds about its unit: only the roles, facts, data and tools the code declared
/// (08.57), and no accept entry (08.61). [`ActionRequest`] and [`crate::setup::SetupRequest`] add their own fields.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitRequest {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative (`""`: the root).
    pub unit: String,
    /// The declared roles: name → their files, unit-relative.
    pub roles: BTreeMap<String, Vec<String>>,
    /// The unit's declared dependencies (03.24): name (normalised by its ecosystem's `names` code) → version, by
    /// ecosystem.
    pub dependencies: BTreeMap<String, BTreeMap<String, String>>,
    /// The declared facts of the unit.
    pub facts: BTreeMap<String, String>,
    /// The declared data, in its consumer's schema.
    pub data: DataSet,
    /// The declared tools.
    pub tools: BTreeMap<String, ToolSlot>,
    /// Every declared tool's config places, in its search order (its tool file's `config.files`, 06.56).
    pub config: BTreeMap<String, Vec<ConfigPlace>>,
    /// The ids of the rules active for the unit, sorted.
    pub active_rules: Vec<RuleId>,
    /// The ids of the packs active in the unit, sorted: an extension reads which packs are active together.
    pub active_packs: Vec<String>,
    /// The code entry's pack's section of `forge.yaml`'s `settings` (07.35); `null` when it has none.
    pub settings: Value,
    /// The invocation's downloads: the run policy's cell, `forbidden` under `FORGE_NO_DOWNLOAD` (06.96, 06.97).
    pub downloads: Downloads,
    /// The call's time left, in milliseconds: a check's own timeout or the run's budget, whichever ends first (08.31,
    /// 08.54); a setup action's (05.108). Its tool calls through the SDK are stopped when it ends (08.55).
    pub timeout_ms: u64,
    /// A directory of the call's own, absolute.
    pub tmp: PathBuf,
}

impl UnitRequest {
    /// Whether the unit declares `package` (its name normalised), at any version.
    pub fn declares(&self, package: &PackageOf) -> bool {
        self.dependencies.get(package.ecosystem.as_str()).is_some_and(|d| d.contains_key(&package.name))
    }

    /// The unit's directory, absolute.
    pub fn unit_dir(&self) -> PathBuf {
        self.root.join(&self.unit)
    }

    /// The files of the declared role `name`.
    pub fn role(&self, name: &str) -> Result<&[String], SdkError> {
        self.roles
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| SdkError::Undeclared { slot: Slot::Role, name: name.to_owned() })
    }

    /// The pack's settings, read as `T` (a pack without a section in `forge.yaml` reads as `null`).
    pub fn settings<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(&self.settings)
            .map_err(|e| SdkError::DataShape { name: "settings".to_owned(), message: e.to_string() })
    }

    /// The value of the declared fact `name`.
    pub fn fact(&self, name: &str) -> Result<&str, SdkError> {
        self.facts
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| SdkError::Undeclared { slot: Slot::Fact, name: name.to_owned() })
    }

    /// The config places of the declared tool `id`, in its search order (none when its tool file has none).
    pub fn config(&self, id: &str) -> Result<&[ConfigPlace], SdkError> {
        self.config
            .get(id)
            .map(Vec::as_slice)
            .ok_or_else(|| SdkError::Undeclared { slot: Slot::Tool, name: id.to_owned() })
    }

    /// The declared tool `id`, resolved; an unavailable one is [`SdkError::ToolUnavailable`].
    pub fn tool(&self, id: &str) -> Result<&ResolvedTool, SdkError> {
        match self.tools.get(id) {
            Some(ToolSlot::Resolved(t)) => Ok(t),
            Some(ToolSlot::Unavailable { note }) => Err(SdkError::ToolUnavailable(note.clone())),
            None => Err(SdkError::Undeclared { slot: Slot::Tool, name: id.to_owned() }),
        }
    }
}

/// What an engine function or pack extension is called with (spec 08 Formats, "Action request"): what it holds
/// about its unit, and the run's own.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionRequest {
    /// What it holds about its unit.
    pub at: UnitRequest,
    /// The rule whose action this is.
    pub rule: RuleRef,
    /// What the run is for.
    pub trigger: Trigger,
    /// The run's files for this action, unit-relative.
    pub files: Vec<String>,
    /// The unit's files (its project files, nested units' included, excluded ones not), unit-relative, sorted.
    pub listing: Vec<String>,
    /// The whole project or the change.
    pub change: Coverage,
    /// This is the by-key run at the base of an action that answered [`BaseRun::InPlace`] (08.71): the tree is the
    /// working one, and the action has its tool read each of these files as the base had it. `None`: the tree is read as
    /// it stands.
    pub as_base: Option<Vec<AsBase>>,
    /// The packages the run's changed manifests declare and their base copies did not, in reading order, each of a
    /// manifest's declarations of one (03.24); empty for the whole project.
    pub new_dependencies: Vec<NewDependency>,
    /// The action's `with`.
    pub with: Map<String, Value>,
}

/// A file the change touched, as the base had it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsBase {
    /// The file, unit-relative; one the change deleted is not there.
    pub file: String,
    /// The file holding its text at the base, absolute: an empty one when the base has no such file.
    pub text: PathBuf,
}

/// A package a change declares.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDependency {
    /// Its ecosystem.
    pub ecosystem: String,
    /// Its name, as its ecosystem compares it (03.27).
    pub name: String,
    /// Its name as the manifest writes it.
    pub written: String,
    /// What the manifest declares of it: a requirement, a range, a table.
    pub value: Value,
    /// The manifest, unit-relative.
    pub file: String,
    /// The line that declares it, from 1; `None` when its format gives none.
    pub line: Option<u32>,
}

impl std::ops::Deref for ActionRequest {
    type Target = UnitRequest;

    fn deref(&self) -> &UnitRequest {
        &self.at
    }
}

impl ActionRequest {
    /// The action's `with`, read as `T`.
    pub fn with<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(Value::Object(self.with.clone()))
            .map_err(|e| SdkError::DataShape { name: "with".to_owned(), message: e.to_string() })
    }
}

/// Whether the code ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It ran; its candidates are its result.
    Ran,
    /// It could not do its work here, for this reason.
    Skipped(String),
    /// A tool it declared cannot run here, or gave no result: the tool's note (06.29, 06.30), as for the rule's own
    /// tool.
    Unavailable(Note),
    /// Forge failed: the `forge-failure` note saying why (08.60).
    Failed(Note),
}

/// Where a candidate is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A line of a file.
    Line {
        /// The path, unit-relative.
        file: String,
        /// The line, from 1.
        line: u32,
        /// The column, from 1, when it is known.
        column: Option<u32>,
    },
    /// A file as a whole.
    File {
        /// The path, unit-relative.
        file: String,
    },
    /// Several files (shown as a count).
    Files {
        /// The paths, unit-relative.
        files: Vec<String>,
    },
    /// No file.
    Nowhere(Nowhere),
}

/// The `nowhere` location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nowhere {
    /// `"nowhere"`.
    Nowhere,
}

/// A finding before the run decides what it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Where it is.
    pub location: Location,
    /// What it says.
    pub message: String,
    /// The tool's own code, when it has one.
    pub code: Option<String>,
    /// How much it weighs.
    pub severity: Severity,
    /// Whether it says that a tool could not read the file, which is said once whichever rules find it.
    pub unread: bool,
    /// What it is compared with the base by, for [`Attribution::ByKey`] and [`Attribution::OnlyNew`].
    pub same: Option<SameAs>,
}

/// What tells a candidate in two runs of its code, one on the tree and one on the tree as it was at the base.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SameAs {
    /// What identifies it, besides its file: never a line number.
    pub key: String,
    /// The other files it is about, unit-relative.
    pub about: Vec<String>,
}

/// How the run attributes the candidates (spec 08.59).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribution {
    /// Taken as they are: the code compared with the base itself (08.48).
    SelfAttributed,
    /// Each candidate is the change's by the file it names (08.41–08.47).
    ByFile,
    /// One in or about a file the change touched counts; of the others, those the same code run at the base does not
    /// give, by file and [`SameAs::key`] (08.71).
    ByKey(BaseRun),
    /// Only those the same code run on the base tree does not give, by [`SameAs::key`] alone, whatever file they are in
    /// (a tool's `only_new`, 06.83).
    OnlyNew,
}

/// Where the code of a by-key action runs again to say what the base had (08.71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseRun {
    /// On the copy of the base tree (08.44).
    OnTree,
    /// In the working tree, its tool reading the change's files as the base had them ([`ActionRequest::as_base`]): no
    /// copy is made.
    InPlace,
}

/// What an engine function or pack extension answers (spec 08 Formats, "Action response").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionResponse {
    /// Whether it ran.
    pub outcome: Outcome,
    /// What it found.
    pub candidates: Vec<Candidate>,
    /// How the run attributes them.
    pub attribution: Attribution,
    /// Notes for the person; one about no item is about the rule (06.30, 08.33).
    pub notes: Vec<Note>,
}

impl ActionResponse {
    /// It ran and found `candidates`.
    pub fn ran(candidates: Vec<Candidate>, attribution: Attribution) -> ActionResponse {
        ActionResponse { outcome: Outcome::Ran, candidates, attribution, notes: Vec::new() }
    }

    /// It could not do its work here, for `why`.
    pub fn skipped(why: impl Into<String>) -> ActionResponse {
        ActionResponse::without_result(Outcome::Skipped(why.into()))
    }

    /// It reads only what a change does, and the run has none.
    pub fn without_change() -> ActionResponse {
        ActionResponse::skipped("it reads only what a change does, and this run has no change")
    }

    /// It could not do its work (08.60): a declared tool that gave no result is a skip with the tool's note; any other
    /// failure is Forge's.
    pub fn failed(error: SdkError) -> ActionResponse {
        match error {
            SdkError::ToolUnavailable(note) => ActionResponse::without_result(Outcome::Unavailable(note)),
            other => ActionResponse::failure(&other),
        }
    }

    /// Forge failed: no candidate, and a `forge-failure` note saying why (08.60).
    pub fn failure(error: &impl std::fmt::Display) -> ActionResponse {
        ActionResponse::without_result(Outcome::Failed(Note::new(NoteKind::ForgeFailure, error.to_string())))
    }

    /// It did not run, for `outcome`.
    fn without_result(outcome: Outcome) -> ActionResponse {
        ActionResponse { outcome, candidates: Vec::new(), attribution: Attribution::ByFile, notes: Vec::new() }
    }

    /// The same response with `note`.
    pub fn with_note(mut self, note: Note) -> ActionResponse {
        self.notes.push(note);
        self
    }
}

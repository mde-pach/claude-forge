//! The contract of engine functions and pack extensions of kind `check` (spec 08, "The contract with engine
//! functions and pack extensions"): one [`ActionRequest`] in, one [`ActionResponse`] out, both JSON with a schema
//! generated from these types (08.56). No environment variable, marker file or stdout text passes between Forge
//! and the code. `forge internal <function>` carries them across a process boundary.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::glob::{Dialect, Glob};
use forge_core::ids::RuleId;
pub use forge_core::output::{NextBy, Note, NoteKind, NoteSubject, Severity};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::data::DataSet;
use crate::error::{SdkError, Slot};
use crate::ports::Ports;

/// A `check`'s code: the request, the ports → the response. It never panics on its inputs and never fails a run by
/// its own failure (08.60): it answers a skip or a `forge-failure` note.
pub type CheckFn = fn(&ActionRequest, &Ports<'_>) -> ActionResponse;

/// The rule whose action this is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleRef {
    /// Its id.
    #[schemars(with = "String")]
    pub id: RuleId,
    /// Its description.
    pub description: String,
    /// Its severity.
    pub severity: Severity,
}

/// Where an after-edit run's files are (spec 08 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LineRange(pub u32, pub u32);

/// The paths that differ from the base (spec 08 Definitions): the run's change, repository-relative, and as a
/// request gives it to pack code, relative to the unit ([`Change::in_unit`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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

    /// The change as the unit at `dir` reads it: every path relative to it (one outside it as it is), the base
    /// copies of the unit's directory.
    pub fn in_unit(&self, dir: &str) -> Change {
        let rel = |p: &String| forge_core::relpath::within(dir, p).map_or_else(|| p.clone(), str::to_owned);
        Change {
            base: self.base.clone(),
            changed: self.changed.iter().map(rel).collect(),
            existing: self.existing.iter().map(rel).collect(),
            in_base: self.in_base.iter().map(rel).collect(),
            unknown: self.unknown.iter().map(rel).collect(),
            added: self.added.iter().map(|(p, r)| (rel(p), r.clone())).collect(),
            base_copies: self.base_copies.join(dir),
        }
    }

    /// Whether `line` (from 1) of `path` is one the change added (08.12).
    pub fn is_added(&self, path: &str, line: u32) -> bool {
        self.added.get(path).is_some_and(|r| r.iter().any(|LineRange(a, b)| *a <= line && line <= *b))
    }
}

/// What the run judges: the whole project (`null`) or a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "Option<Change>", into = "Option<Change>")]
pub enum Coverage {
    /// The whole project, no base.
    Whole,
    /// A change against its base.
    Change(Change),
}

impl From<Option<Change>> for Coverage {
    fn from(c: Option<Change>) -> Coverage {
        c.map_or(Coverage::Whole, Coverage::Change)
    }
}

impl From<Coverage> for Option<Change> {
    fn from(c: Coverage) -> Option<Change> {
        match c {
            Coverage::Whole => None,
            Coverage::Change(c) => Some(c),
        }
    }
}

/// A declared tool as the run's tool table resolved it (chapter 06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "kebab-case")]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResolvedTool {
    /// The program.
    pub program: PathBuf,
    /// The arguments before the operation's own.
    pub args: Vec<String>,
    /// The resolved version: none for a tool Forge only finds (a tool file without `versions`).
    pub version: Option<String>,
}

/// A place a tool reads its settings from: one of its tool file's `config.locations` (06.56).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfigPlace {
    /// The file name, relative to the directory searched.
    pub file: String,
    /// The table of a shared TOML or JSON file (a key path).
    #[schemars(with = "Option<String>")]
    pub table: Option<forge_core::keypath::Segments>,
    /// The INI section of a shared file.
    pub section: Option<String>,
    /// Whether the file is the tool's even without its table or section.
    pub always: bool,
}

impl ConfigPlace {
    /// The settings `text`, this place's file, holds here: the table's value, the section's keys (forge-core's
    /// INI reader), the whole file's text as a string; `None` when the part is not there or the file does not
    /// parse.
    pub fn read(&self, text: &str) -> Option<Value> {
        if let Some(section) = &self.section {
            let ini = forge_core::ini::Ini::parse(text).ok()?;
            ini.has_section(section)
                .then(|| Value::Object(ini.items(section).into_iter().map(|(k, v)| (k, Value::String(v))).collect()))
        } else if let Some(table) = &self.table {
            let doc = if self.file.ends_with(".toml") {
                forge_core::toml_doc::parse(text).ok()?
            } else {
                serde_json::from_str(text).ok()?
            };
            table.get(&doc).filter(|v| v.is_object()).cloned()
        } else {
            Some(Value::String(text.to_owned()))
        }
    }
}

/// Whether the call may download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Downloads {
    /// Downloads are allowed.
    Allowed,
    /// Nothing is downloaded.
    Forbidden,
}

/// What every request to pack code holds about its unit: only the roles, facts, data and tools the code declared
/// (08.57), and no accept entry (08.61). [`ActionRequest`] and [`crate::setup::SetupRequest`] add their own fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UnitRequest {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative (`""`: the root).
    pub unit: String,
    /// The declared roles: name → their files, unit-relative.
    pub roles: BTreeMap<String, Vec<String>>,
    /// The unit's declared dependencies (03.24): name (normalised by its ecosystem's `names` code) → version, by
    /// ecosystem.
    #[serde(default)]
    pub dependencies: BTreeMap<String, BTreeMap<String, String>>,
    /// The declared facts of the unit.
    pub facts: BTreeMap<String, String>,
    /// The declared data, in its consumer's schema.
    #[schemars(with = "BTreeMap<String, Value>")]
    pub data: DataSet,
    /// The declared tools.
    pub tools: BTreeMap<String, ToolSlot>,
    /// Every declared tool's config places, in its search order (its tool file's `config.locations`, 06.56).
    #[serde(default)]
    pub config: BTreeMap<String, Vec<ConfigPlace>>,
    /// The ids of the rules active for the unit, sorted.
    #[schemars(with = "Vec<String>")]
    pub active_rules: Vec<RuleId>,
    /// The ids of the packs active in the unit, sorted: an extension reads which packs are active together.
    #[serde(default)]
    pub active_packs: Vec<String>,
    /// The code entry's pack's section of `forge.yaml`'s `settings` (07.35); `null` when it has none.
    pub settings: Value,
}

impl UnitRequest {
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionRequest {
    /// What it holds about its unit.
    #[serde(flatten)]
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
    /// The action's `with`.
    pub with: Map<String, Value>,
    /// The invocation's downloads: the run policy's cell, `forbidden` under `FORGE_NO_DOWNLOAD` (06.96, 06.97).
    pub downloads: Downloads,
    /// The action's time left, in milliseconds: its own timeout or the run's budget, whichever ends first (08.31,
    /// 08.54). Its tool calls through the SDK are stopped when it ends (08.55).
    pub timeout_ms: u64,
    /// A directory of the call's own, absolute.
    pub tmp: PathBuf,
}

impl std::ops::Deref for ActionRequest {
    type Target = UnitRequest;

    fn deref(&self) -> &UnitRequest {
        &self.at
    }
}

impl ActionRequest {
    /// The unit's files `glob` matches (spec 03's file glob), in the listing's order.
    pub fn listed(&self, glob: &str) -> Result<Vec<&str>, SdkError> {
        let g = Glob::new(glob, Dialect::FILES).map_err(SdkError::Glob)?;
        Ok(self.listing.iter().map(String::as_str).filter(|f| g.is_match(f)).collect())
    }

    /// The action's `with`, read as `T`.
    pub fn with<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(Value::Object(self.with.clone()))
            .map_err(|e| SdkError::DataShape { name: "with".to_owned(), message: e.to_string() })
    }
}

/// Whether the code ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// It ran; its candidates are its result.
    Ran,
    /// It could not do its work here, for this reason.
    Skipped(String),
    /// A tool it declared cannot run here: the tool's note (06.29, 06.30), as for the rule's own tool.
    Unavailable(Note),
}

/// Where a candidate is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Location {
    /// A line of a file.
    Line {
        /// The path, unit-relative.
        file: String,
        /// The line, from 1.
        line: u32,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Nowhere {
    /// `"nowhere"`.
    Nowhere,
}

/// A finding before the run decides what it means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Candidate {
    /// Where it is.
    pub location: Location,
    /// What it says.
    pub message: String,
    /// The tool's own code, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// How much it weighs.
    pub severity: Severity,
}

/// How the run attributes the candidates (spec 08.59).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Attribution {
    /// Taken as they are: the code compared with the base itself (08.48).
    #[serde(rename = "self")]
    SelfAttributed,
    /// Each candidate is the change's by the file it names (08.41–08.47).
    ByFile,
}

/// What an engine function or pack extension answers (spec 08 Formats, "Action response").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
        ActionResponse {
            outcome: Outcome::Skipped(why.into()),
            candidates: Vec::new(),
            attribution: Attribution::ByFile,
            notes: Vec::new(),
        }
    }

    /// It could not run a tool it declared: the tool's note (06.29).
    pub fn unavailable(note: Note) -> ActionResponse {
        ActionResponse { outcome: Outcome::Unavailable(note), ..ActionResponse::ran(Vec::new(), Attribution::ByFile) }
    }

    /// It failed: no candidate, and a `forge-failure` note saying why (08.60).
    pub fn failure(error: &impl std::fmt::Display) -> ActionResponse {
        ActionResponse::ran(Vec::new(), Attribution::ByFile)
            .with_note(Note::new(NoteKind::ForgeFailure, error.to_string()))
    }

    /// The same response with `note`.
    pub fn with_note(mut self, note: Note) -> ActionResponse {
        self.notes.push(note);
        self
    }
}

/// The JSON Schemas of the action request and response (08.56), by name.
pub fn schemas() -> Vec<(&'static str, Value)> {
    vec![
        ("action-request", schemars::schema_for!(ActionRequest).to_value()),
        ("action-response", schemars::schema_for!(ActionResponse).to_value()),
    ]
}

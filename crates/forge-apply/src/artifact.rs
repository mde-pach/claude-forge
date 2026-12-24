//! The desired state of a level (spec 10 "Desired state"): every artifact it wants, each with its ownership and
//! audience. Built by [`crate::desired`] from the plan, the decisions and this machine's facts; the empty desired
//! state ([`Desired::empty`]) is what `forge remove` applies.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::{ReleaseVersion, SetupId, ToolId};
use forge_packs::model::items::Level;
use serde_json::Value;

use crate::place::ArtifactPath;
use forge_core::keypath::Segments;

/// Who an artifact is for (spec 10 "Audience").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Audience {
    /// Committed with the repository, the same for every clone; in the shared record.
    Shared,
    /// This clone or this machine only; in the machine record (at user level, in the user record).
    Machine,
}

/// What Forge may do to an artifact (spec 10 Formats, "Ownership"). Every change apply makes carries one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum Ownership {
    /// A whole file: written whole, deleted on remove.
    Owned,
    /// A settings entry: added, removed on remove.
    Entry,
    /// A marked block in a hook manager's file.
    Block,
    /// The include line (or an owned key) in the project's config of a tool, once its include setup is accepted.
    Included,
    /// A server's runtime directory: never written, deleted on remove.
    Runtime,
    /// What an accepted setup changed: the project's from then on, never recorded.
    SetupWritten,
}

/// What Forge proposes rather than writes: changes the person accepts one by one, and declining one leaves the
/// rest of the apply going (05.87, 10.40).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proposal {
    /// Git's pre-commit hook (10.41): a terminal or `--yes`.
    GitHook,
    /// A hook manager's block (10.42): a terminal or `--pre-commit`.
    Block,
    /// A tool's include setup (05.87).
    Include(SetupId),
}

/// The consent a change needs before it is written (10.7, 10.9).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Consent {
    /// None: owned files, machine entries of a project.
    None,
    /// A yes for files others also write (shared entries, user settings): declining cancels the apply (10.8).
    Confirm,
    /// The proposals it makes, each asked on its own: written once every one is accepted.
    Proposed(BTreeSet<Proposal>),
}

impl Consent {
    /// The consent of a change that makes `proposal` alone.
    pub(crate) fn proposed(proposal: Proposal) -> Consent {
        Consent::Proposed(BTreeSet::from([proposal]))
    }
}

/// The permissions a written owned file gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileMode {
    /// The file's own, `0666` less the umask for a new one.
    Plain,
    /// Executable (`0755`): git's pre-commit hook.
    Executable,
}

/// A whole file Forge owns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedFile {
    /// Where.
    pub path: ArtifactPath,
    /// Its whole content.
    pub content: String,
    /// Its permissions.
    pub mode: FileMode,
    /// Who it is for.
    pub audience: Audience,
    /// Written only once proposed and accepted (git's hook), else [`Consent::None`].
    pub consent: Consent,
}

/// How an entry is put into its file (10.15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryForm {
    /// One item appended to the array at the path.
    Append,
    /// The value set at the path, only when the path is absent.
    SetIfAbsent,
}

/// One settings entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The settings file.
    pub file: ArtifactPath,
    /// The path in it.
    pub key: Segments,
    /// The array item or the value.
    pub value: Value,
    /// How it is put in.
    pub form: EntryForm,
    /// Who it is for.
    pub audience: Audience,
}

/// Where a hook manager's block goes in its file (pack data `hook-managers`, chapter 10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockForm {
    /// Appended at the end of a shell script.
    Shell,
    /// One item appended to a top-level YAML list.
    YamlList {
        /// The list's key.
        list: String,
    },
    /// One key added to a YAML map at a path of keys.
    YamlMap {
        /// The keys down to the map.
        map: Vec<String>,
        /// The keys beside the map that leave the file alone when it has one.
        unless: Vec<String>,
    },
}

/// The commit-time check's block in a hook manager's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The manager's file.
    pub file: ArtifactPath,
    /// The manager (its data key).
    pub manager: String,
    /// Where it goes.
    pub form: BlockForm,
    /// Its lines, unindented: the manager's form of the check.
    pub lines: Vec<String>,
}

/// A tool's include line (or its owned keys) in the project's config at one location.
#[derive(Debug, Clone, PartialEq)]
pub struct Include {
    /// The project's config file.
    pub file: ArtifactPath,
    /// The tool.
    pub tool: ToolId,
    /// The include setup proposing it.
    pub setup: SetupId,
    /// Each key Forge owns there and its value (the include path, or an owned key's level).
    pub keys: Vec<(Segments, Value)>,
    /// Whether its setup is decided `off` (05.90): one that is not there is neither proposed nor written.
    pub declined: bool,
    /// The project's config made to include it, as the tool's dialect edits it.
    pub edit: forge_tools::config::IncludeEdit,
}

/// A server's runtime directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    /// The directory.
    pub path: ArtifactPath,
}

/// What the shared record says besides its artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// The Forge version that wrote it (the launcher's pin, 12.21).
    pub forge: ReleaseVersion,
    /// The Claude Code minimum of that version.
    pub claude_code_min: String,
    /// The plan's fingerprint.
    pub plan: String,
    /// Each active rule and policy id → sha256 of its definition.
    pub rules: BTreeMap<String, String>,
    /// Each active capability id → sha256 of its definition.
    pub capabilities: BTreeMap<String, String>,
    /// Each file role the active rules use → its patterns.
    pub roles: BTreeMap<String, Vec<String>>,
    /// The tool pins of this Forge version.
    pub tools: BTreeMap<String, String>,
}

impl Meta {
    /// What a first write that was not finished says: the Forge that wrote it, and nothing of a plan (10.54).
    pub(crate) fn unfinished(&self) -> Meta {
        Meta {
            forge: self.forge.clone(),
            claude_code_min: self.claude_code_min.clone(),
            plan: String::new(),
            rules: BTreeMap::new(),
            capabilities: BTreeMap::new(),
            roles: BTreeMap::new(),
            tools: BTreeMap::new(),
        }
    }
}

/// Everything a level wants. Two builds on the same inputs are equal (10.3).
#[derive(Debug, Clone)]
pub struct Desired {
    /// The level.
    pub level: Level,
    /// What the record says besides its artifacts; `None` for the empty desired state.
    pub meta: Option<Meta>,
    /// Owned files.
    pub files: Vec<OwnedFile>,
    /// Settings entries.
    pub entries: Vec<Entry>,
    /// Hook manager blocks.
    pub blocks: Vec<Block>,
    /// Includes and owned keys.
    pub includes: Vec<Include>,
    /// Runtime directories.
    pub runtime: Vec<Runtime>,
}

impl Desired {
    /// The empty desired state: no artifact (what `forge remove` applies, 10.60).
    pub fn empty(level: Level) -> Desired {
        Desired {
            level,
            meta: None,
            files: Vec::new(),
            entries: Vec::new(),
            blocks: Vec::new(),
            includes: Vec::new(),
            runtime: Vec::new(),
        }
    }
}

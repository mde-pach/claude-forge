//! The record (spec 10 "The record"): what the last apply put in place, in one format and two stores — the shared
//! record (`forge.lock`, or the user record at user level) and the project's machine record. Read and written only
//! here; `forge remove` reads nothing else (10.57). The launcher reads the shared record's `forge` key with forge-core's
//! `version::lock_pin`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_packs::model::items::Level;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::artifact::{Audience, Meta};
use crate::change::{Ended, RecordOp, apply_ops};
use crate::place::{ArtifactPath, Bases, PathError, Root, SHARED_RECORD, SettingsFile, USER_RECORD};
use forge_core::hash::Sha256Hex;
use forge_core::ids::ReleaseVersion;
use forge_core::keypath::Segments;
use forge_core::lines::sides;
use forge_core::undo::Hunk;
use forge_core::version::LOCK_ADVICE;

/// The shared record's first line.
pub const HEADER: &str = "# Generated file: do not edit.";

/// A recorded value: a string, or any other JSON value as its text (stable order, comparable).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecValue {
    /// A string.
    Str(String),
    /// Any other JSON value, as compact JSON text.
    Json(String),
}

impl RecValue {
    /// The recorded form of a JSON value.
    pub fn of(v: &Value) -> RecValue {
        match v {
            Value::String(s) => RecValue::Str(s.clone()),
            other => RecValue::Json(other.to_string()),
        }
    }

    /// The JSON value.
    pub fn value(&self) -> Value {
        match self {
            RecValue::Str(s) => Value::String(s.clone()),
            RecValue::Json(j) => serde_json::from_str(j).unwrap_or(Value::Null),
        }
    }
}

/// One recorded artifact.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Recorded {
    /// An owned file and the hash of the bytes written.
    File {
        /// The file.
        path: ArtifactPath,
        /// The bytes' sha256.
        hash: Sha256Hex,
    },
    /// A settings entry.
    Entry {
        /// The settings file.
        file: ArtifactPath,
        /// The path in it.
        key: Segments,
        /// The item or value.
        value: RecValue,
    },
    /// A marked block.
    Block {
        /// The manager's file.
        file: ArtifactPath,
        /// The manager.
        manager: String,
        /// The sha256 of the block's lines, indentation removed.
        hash: Sha256Hex,
    },
    /// An include line or owned key.
    Include {
        /// The project's config.
        file: ArtifactPath,
        /// The tool.
        tool: String,
        /// The key.
        key: Segments,
        /// The include path or the key's value.
        value: RecValue,
    },
    /// What Forge's writes of a file the project also writes changed in it, while something of Forge's is there
    /// (10.62): the way back to the project's own text, whatever Forge had to write or replace to make place.
    Edited {
        /// The file.
        file: ArtifactPath,
        /// Whether Forge created it.
        created: bool,
        /// The sha256 of the whole file as written.
        hash: Sha256Hex,
        /// Each changed part, and what it was.
        undo: Vec<Hunk>,
    },
    /// A runtime directory.
    Runtime {
        /// The directory.
        path: ArtifactPath,
    },
}

impl Recorded {
    /// The file or directory it is in.
    pub fn path(&self) -> &ArtifactPath {
        match self {
            Recorded::File { path, .. } | Recorded::Runtime { path } => path,
            Recorded::Entry { file, .. }
            | Recorded::Block { file, .. }
            | Recorded::Include { file, .. }
            | Recorded::Edited { file, .. } => file,
        }
    }

    /// Whether it is a part of a file the project also writes.
    pub(crate) fn is_part(&self) -> bool {
        matches!(self, Recorded::Entry { .. } | Recorded::Block { .. } | Recorded::Include { .. })
    }
}

/// How a store of a level is on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kept {
    /// There is none.
    #[default]
    Absent,
    /// It is there.
    Whole,
    /// It is there as git left it in a merge, in conflict: what either side records is Forge's (10.92).
    InConflict,
}

/// Everything recorded at one level, each artifact with its audience (which store holds it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// The shared record's version keys and tables; `None` when there is no shared record.
    pub meta: Option<Meta>,
    /// The artifacts.
    pub items: BTreeSet<(Audience, Recorded)>,
    /// How the shared (or user) record is on disk.
    pub shared: Kept,
    /// How the machine record is on disk.
    pub machine: Kept,
}

/// A record that cannot be used (10.55, 10.56).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    /// It cannot be read or does not parse.
    #[error("{}: {message}; {advice}", path.display())]
    Unreadable {
        /// The record.
        path: PathBuf,
        /// Why.
        message: String,
        /// What to do.
        advice: &'static str,
    },
    /// It parses but lists what Forge never writes.
    #[error("{}: refused: {}; {advice}", path.display(), problems.join("; "))]
    Refused {
        /// The record.
        path: PathBuf,
        /// Each problem.
        problems: Vec<String>,
        /// What to do.
        advice: &'static str,
    },
}

/// What to do about a record that cannot be used.
fn advice(path: &Path) -> &'static str {
    match path.file_name().and_then(|n| n.to_str()) {
        Some(SHARED_RECORD) => LOCK_ADVICE,
        Some(USER_RECORD) => "delete it and run `claude-forge apply --user`",
        _ => "delete it and run `claude-forge apply`",
    }
}

/// A store as TOML holds it, read and written through serde. Its field order is spec 10's layout; a key Forge never
/// writes is refused (10.56).
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wire {
    #[serde(skip_serializing_if = "Option::is_none")]
    forge: Option<ReleaseVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    claude_code_min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    rules: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    capabilities: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    roles: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tools: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<WireFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    entries: Vec<WireEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<WireBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    includes: Vec<WireInclude>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    edited: Vec<WireEdited>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    runtime: Vec<WireRuntime>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireFile {
    path: String,
    hash: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireEntry {
    file: String,
    path: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireBlock {
    file: String,
    manager: String,
    hash: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireInclude {
    file: String,
    tool: String,
    path: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    json: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireEdited {
    file: String,
    created: bool,
    hash: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    undo: Vec<Hunk>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WireRuntime {
    path: String,
}

/// The git hook Forge writes as an owned file (10.40), wherever the hooks directory is.
const COMMIT_HOOK: &str = "pre-commit";

/// One store's parse, checked against what Forge writes at this level and audience.
struct Reader<'a> {
    bases: &'a Bases,
    audience: Audience,
    problems: Vec<String>,
}

impl Reader<'_> {
    fn path(&mut self, s: &str) -> Option<ArtifactPath> {
        match ArtifactPath::parse_recorded(s, self.bases.level()) {
            Ok(p) => Some(p),
            Err(e @ (PathError::NotRelative(_) | PathError::Segment(_) | PathError::Backslash(_))) => {
                self.problems.push(e.to_string());
                None
            }
        }
    }

    fn value(&mut self, at: &str, value: Option<String>, json: Option<String>) -> Option<RecValue> {
        match (value, json) {
            (Some(s), None) => Some(RecValue::Str(s)),
            (None, Some(j)) => match serde_json::from_str::<Value>(&j) {
                Ok(v) => Some(RecValue::of(&v)),
                Err(e) => {
                    self.problems.push(format!("{at}: json is not JSON ({e})"));
                    None
                }
            },
            _ => {
                self.problems.push(format!("{at}: exactly one of value and json"));
                None
            }
        }
    }

    /// The settings files an entry of this store may be in.
    fn entry_files(&self) -> Vec<ArtifactPath> {
        match (self.bases.level(), self.audience) {
            (Level::User, _) => vec![self.bases.settings(SettingsFile::Settings)],
            (Level::Project, Audience::Shared) => {
                vec![self.bases.settings(SettingsFile::Settings), self.bases.settings(SettingsFile::Mcp)]
            }
            (Level::Project, Audience::Machine) => vec![self.bases.settings(SettingsFile::Local)],
        }
    }

    /// 10.56: an owned file only where Forge writes one: inside a dot-directory of the base (`.claude/`, `.forge/`,
    /// a server's directory), a commit hook, or Claude Code's directory.
    fn owned_place(&mut self, path: &ArtifactPath) {
        let rel = path.rel();
        if self.bases.level() == Level::Project
            && path.root() == Root::Base
            && !forge_core::relpath::in_dot_dir(rel)
            && path.name() != COMMIT_HOOK
        {
            self.problems.push(format!("{rel}: Forge writes no owned file there"));
        }
    }

    /// A hash as Forge writes one: lowercase.
    fn hash(&mut self, at: &str, hash: &str) -> Option<Sha256Hex> {
        let read = Sha256Hex::parse(hash).ok().filter(|h| h.as_str() == hash);
        if read.is_none() {
            self.problems.push(format!("{at}: hash is not a lowercase sha256"));
        }
        read
    }

    fn file(&mut self, f: WireFile) -> Option<Recorded> {
        let hash = self.hash(&f.path, &f.hash);
        if f.path == SHARED_RECORD || f.path == USER_RECORD {
            self.problems.push(format!("{}: Forge never writes a record as an owned file", f.path));
        }
        let path = self.path(&f.path)?;
        self.owned_place(&path);
        Some(Recorded::File { path, hash: hash? })
    }

    fn entry(&mut self, e: WireEntry, allowed: &[ArtifactPath]) -> Option<Recorded> {
        let key = Segments::new(e.path);
        let value = self.value(&format!("{} {key}", e.file), e.value, e.json);
        let (file, value) = (self.path(&e.file)?, value?);
        if !allowed.contains(&file) {
            self.problems.push(format!("{}: Forge writes no settings entry there", e.file));
            return None;
        }
        Some(Recorded::Entry { file, key, value })
    }

    fn block(&mut self, b: WireBlock) -> Option<Recorded> {
        let hash = self.hash(&b.file, &b.hash);
        let file = self.path(&b.file)?;
        Some(Recorded::Block { file, manager: b.manager, hash: hash? })
    }

    fn include(&mut self, i: WireInclude) -> Option<Recorded> {
        let key = Segments::new(i.path);
        let value = self.value(&format!("{} {key}", i.file), i.value, i.json);
        let (file, value) = (self.path(&i.file)?, value?);
        Some(Recorded::Include { file, tool: i.tool, key, value })
    }

    fn edited(&mut self, e: WireEdited) -> Option<Recorded> {
        let hash = self.hash(&e.file, &e.hash);
        let file = self.path(&e.file)?;
        Some(Recorded::Edited { file, created: e.created, hash: hash?, undo: e.undo })
    }

    /// 10.56: a file Forge is recorded to have edited is one it has a part in.
    fn edited_have_parts(&mut self, items: &[Recorded]) {
        for edited in items.iter().filter(|r| matches!(r, Recorded::Edited { .. })) {
            let file = edited.path();
            if !items.iter().any(|r| r.is_part() && r.path() == file) {
                self.problems.push(format!("{file}: recorded as edited, with nothing of Forge's in it"));
            }
        }
    }

    fn read(&mut self, w: Wire) -> Store {
        let allowed = self.entry_files();
        let mut out: Vec<Recorded> = w.files.into_iter().filter_map(|f| self.file(f)).collect();
        out.extend(w.entries.into_iter().filter_map(|e| self.entry(e, &allowed)));
        out.extend(w.blocks.into_iter().filter_map(|b| self.block(b)));
        out.extend(w.includes.into_iter().filter_map(|i| self.include(i)));
        out.extend(w.edited.into_iter().filter_map(|e| self.edited(e)));
        out.extend(w.runtime.into_iter().filter_map(|r| Some(Recorded::Runtime { path: self.path(&r.path)? })));
        if self.bases.level() == Level::User
            && out.iter().any(|r| matches!(r, Recorded::Include { .. } | Recorded::Block { .. }))
        {
            self.problems.push("the user level writes no include or block".to_owned());
        }
        let meta = w.forge.map(|forge| Meta {
            forge,
            claude_code_min: w.claude_code_min.unwrap_or_default(),
            plan: w.plan.unwrap_or_default(),
            rules: w.rules,
            capabilities: w.capabilities,
            roles: w.roles,
            tools: w.tools,
        });
        (meta, out)
    }
}

/// The version keys `wire` holds.
pub(crate) fn meta_of(wire: Wire, bases: &Bases) -> Result<Option<Meta>, Vec<String>> {
    let mut reader = Reader { bases, audience: Audience::Shared, problems: Vec::new() };
    let (meta, _) = reader.read(wire);
    if reader.problems.is_empty() { Ok(meta) } else { Err(reader.problems) }
}

/// The artifacts of `wire`, each for `audience`, checked as a store's are.
pub(crate) fn items_of(wire: Wire, bases: &Bases, audience: Audience) -> Result<Vec<Recorded>, Vec<String>> {
    let mut reader = Reader { bases, audience, problems: Vec::new() };
    let (_, items) = reader.read(wire);
    if reader.problems.is_empty() { Ok(items) } else { Err(reader.problems) }
}

/// One store as read: its version keys and tables, and its artifacts.
type Store = (Option<Meta>, Vec<Recorded>);

/// The store at `path` and how it is there; one git left in conflict is what both its sides hold, with the version keys
/// of the side the newer Forge wrote.
fn read_store(path: &Path, bases: &Bases, audience: Audience) -> Result<(Kept, Store), RecordError> {
    let advice = advice(path);
    let unreadable = |path: &Path, message| RecordError::Unreadable { path: path.to_owned(), message, advice };
    let refused = |problems| RecordError::Refused { path: path.to_owned(), problems, advice };
    let text = forge_core::fs::read_optional_text(path).map_err(|e| unreadable(&e.path, e.source.to_string()))?;
    let Some(text) = text else { return Ok((Kept::Absent, Store::default())) };
    let one = |text: &str| -> Result<Store, RecordError> {
        let wire: Wire = toml::from_str(text).map_err(|e| match e.message() {
            unknown if unknown.starts_with("unknown field") => refused(vec![unknown.to_owned()]),
            message => unreadable(path, message.to_owned()),
        })?;
        let mut reader = Reader { bases, audience, problems: Vec::new() };
        let store = reader.read(wire);
        reader.edited_have_parts(&store.1);
        if reader.problems.is_empty() { Ok(store) } else { Err(refused(reader.problems)) }
    };
    let Some([ours, theirs]) = sides(&text) else { return Ok((Kept::Whole, one(&text)?)) };
    let ((ours, mut items), (theirs, more)) = (one(&ours)?, one(&theirs)?);
    items.extend(more);
    let written_by = |m: &Option<Meta>| m.as_ref().map(|m| m.forge.version().clone());
    let meta = if written_by(&ours) < written_by(&theirs) { theirs } else { ours };
    Ok((Kept::InConflict, (meta, items)))
}

impl Record {
    /// Reads the level's records: the shared (or user) record, and the machine record at project level. A
    /// missing record reads as empty; `shared` and `machine` say which exist.
    pub fn read(bases: &Bases) -> Result<Record, RecordError> {
        let shared_audience = match bases.level() {
            Level::Project => Audience::Shared,
            Level::User => Audience::Machine,
        };
        let (shared, (meta, items)) = read_store(&bases.shared_record(), bases, shared_audience)?;
        let (machine, (_, more)) = match bases.machine_record() {
            Some(p) => read_store(p, bases, Audience::Machine)?,
            None => (Kept::Absent, Store::default()),
        };
        let items = items.into_iter().map(|i| (shared_audience, i));
        let items = items.chain(more.into_iter().map(|i| (Audience::Machine, i))).collect();
        Ok(Record { meta, items, shared, machine })
    }

    /// Whether there is no record of the artifacts of `audience` at `level`: nothing says what Forge wrote (10.93).
    pub(crate) fn lacks(&self, level: Level, audience: Audience) -> bool {
        let store = match (level, audience) {
            (Level::Project, Audience::Machine) => self.machine,
            (Level::User, _) | (Level::Project, Audience::Shared) => self.shared,
        };
        store == Kept::Absent
    }

    /// Whether a store is to be written again whatever it holds: git left it in conflict.
    pub(crate) fn in_conflict(&self) -> bool {
        [self.shared, self.machine].contains(&Kept::InConflict)
    }

    /// What the level records of this machine's files: a repository's machine record, or the user record (10.39).
    pub fn on_machine(bases: &Bases) -> Result<Vec<Recorded>, RecordError> {
        let path = bases.machine_record().map_or_else(|| bases.shared_record(), Path::to_owned);
        read_store(&path, bases, Audience::Machine).map(|(_, (_, items))| items)
    }

    /// The record once `ops` are made. Its version keys are what the last write that was finished planned with, `new`
    /// for this one: an unfinished write keeps those there were (10.54).
    pub(crate) fn after<'o>(
        &self,
        ops: impl IntoIterator<Item = &'o RecordOp>,
        new: Option<&Meta>,
        ended: Ended,
    ) -> Record {
        let mut items = self.items.clone();
        apply_ops(&mut items, ops);
        let kept = || self.meta.clone().or_else(|| new.map(Meta::unfinished));
        let meta = match ended {
            Ended::Whole => new.cloned().or_else(kept),
            Ended::Partly => kept(),
        };
        Record { meta, items, ..self.clone() }
    }

    /// The Forge version the shared record pins, if any.
    pub fn applied_with(&self) -> Option<&ReleaseVersion> {
        self.meta.as_ref().map(|m| &m.forge)
    }

    /// The texts of the stores: the shared (or user) record and the machine record, `None` for a store to delete
    /// (10.54: a record listing no artifact is deleted). Same state, same bytes.
    pub fn render(&self, level: Level) -> (Option<String>, Option<String>) {
        match level {
            Level::User => {
                let all: Vec<&Recorded> = self.items.iter().map(|(_, r)| r).collect();
                (render_store(self.meta.as_ref(), &all), None)
            }
            Level::Project => {
                let of = |a: Audience| -> Vec<&Recorded> {
                    self.items.iter().filter(|(x, _)| *x == a).map(|(_, r)| r).collect()
                };
                (render_store(self.meta.as_ref(), &of(Audience::Shared)), render_store(None, &of(Audience::Machine)))
            }
        }
    }
}

/// A recorded value as the record's `value` or `json` key.
fn value_keys(v: &RecValue) -> (Option<String>, Option<String>) {
    match v {
        RecValue::Str(s) => (Some(s.clone()), None),
        RecValue::Json(j) => (None, Some(j.clone())),
    }
}

fn render_store(meta: Option<&Meta>, items: &[&Recorded]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let body = toml::to_string(&wire(meta, items.iter().copied()))
        .expect("a record's strings, lists and tables serialize as TOML");
    Some(format!("{HEADER}\n{body}"))
}

/// A store holding `meta` and `items`, as it is written.
pub(crate) fn wire<'r>(meta: Option<&Meta>, items: impl IntoIterator<Item = &'r Recorded>) -> Wire {
    let mut w = Wire::default();
    if let Some(m) = meta {
        w.forge = Some(m.forge.clone());
        w.claude_code_min = Some(m.claude_code_min.clone());
        w.plan = Some(m.plan.clone()).filter(|plan| !plan.is_empty());
        w.rules = m.rules.clone();
        w.capabilities = m.capabilities.clone();
        w.roles = m.roles.clone();
        w.tools = m.tools.clone();
    }
    // Recorded's order is by kind, then path, then entry: the stable order 10's Formats asks for.
    for r in items {
        match r {
            Recorded::File { path, hash } => {
                w.files.push(WireFile { path: path.recorded(), hash: hash.to_string() });
            }
            Recorded::Entry { file, key, value } => {
                let (value, json) = value_keys(value);
                w.entries.push(WireEntry { file: file.recorded(), path: key.segments().to_vec(), value, json });
            }
            Recorded::Block { file, manager, hash } => {
                w.blocks.push(WireBlock { file: file.recorded(), manager: manager.clone(), hash: hash.to_string() })
            }
            Recorded::Include { file, tool, key, value } => {
                let (value, json) = value_keys(value);
                w.includes.push(WireInclude {
                    file: file.recorded(),
                    tool: tool.clone(),
                    path: key.segments().to_vec(),
                    value,
                    json,
                });
            }
            Recorded::Edited { file, created, hash, undo } => w.edited.push(WireEdited {
                file: file.recorded(),
                created: *created,
                hash: hash.to_string(),
                undo: undo.clone(),
            }),
            Recorded::Runtime { path } => w.runtime.push(WireRuntime { path: path.recorded() }),
        }
    }
    w
}

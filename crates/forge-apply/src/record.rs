//! The record (spec 10 "The record"): what the last apply put in place, in one format and two stores — the shared
//! record (`forge.lock`, or the user record at user level) and the project's machine record. Read and written only
//! here; `forge remove` reads nothing else (10.57). The launcher reads the shared record's first key, `forge`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use forge_packs::model::items::Level;
use serde::Deserialize;
use serde_json::Value;

use crate::artifact::Audience;
use crate::place::{ArtifactPath, Bases, KeyPath, PathError, Root, SettingsFile};

/// The shared record's first line.
pub const HEADER: &str = "# Generated file: do not edit.";

/// What the shared record says besides its artifacts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Meta {
    /// The Forge version that wrote it (the launcher's pin).
    pub forge: String,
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
        /// Lowercase hex sha256.
        hash: String,
    },
    /// A settings entry.
    Entry {
        /// The settings file.
        file: ArtifactPath,
        /// The path in it.
        key: KeyPath,
        /// The item or value.
        value: RecValue,
        /// Whether Forge created the settings file.
        file_created: bool,
    },
    /// A marked block.
    Block {
        /// The manager's file.
        file: ArtifactPath,
        /// The manager.
        manager: String,
        /// Whether Forge created the file.
        created: bool,
        /// The sha256 of the block's lines, indentation removed.
        hash: String,
    },
    /// An include line or owned key.
    Include {
        /// The project's config.
        file: ArtifactPath,
        /// The tool.
        tool: String,
        /// The key.
        key: KeyPath,
        /// The include path or the key's value.
        value: RecValue,
        /// Whether Forge created the config.
        created: bool,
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
            | Recorded::Include { file, .. } => file,
        }
    }
}

/// Everything recorded at one level, each artifact with its audience (which store holds it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// The shared record's version keys and tables; `None` when there is no shared record.
    pub meta: Option<Meta>,
    /// The artifacts.
    pub items: BTreeSet<(Audience, Recorded)>,
}

/// A record that cannot be used (10.55, 10.56).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    /// It cannot be read or does not parse.
    #[error("{}: {message}; fix it or delete it", path.display())]
    Unreadable {
        /// The record.
        path: PathBuf,
        /// Why.
        message: String,
    },
    /// It parses but lists what Forge never writes.
    #[error("{}: refused: {}", path.display(), problems.join("; "))]
    Refused {
        /// The record.
        path: PathBuf,
        /// Each problem.
        problems: Vec<String>,
    },
}

#[derive(Deserialize)]
struct Wire {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    forge: Option<String>,
    claude_code_min: Option<String>,
    plan: Option<String>,
    #[serde(default)]
    rules: BTreeMap<String, String>,
    #[serde(default)]
    capabilities: BTreeMap<String, String>,
    #[serde(default)]
    roles: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    tools: BTreeMap<String, String>,
    #[serde(default)]
    files: Vec<WireFile>,
    #[serde(default)]
    entries: Vec<WireEntry>,
    #[serde(default)]
    blocks: Vec<WireBlock>,
    #[serde(default)]
    includes: Vec<WireInclude>,
    #[serde(default)]
    runtime: Vec<WireRuntime>,
}

#[derive(Deserialize)]
struct WireFile {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    path: String,
    hash: String,
}

#[derive(Deserialize)]
struct WireEntry {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    file: String,
    path: Vec<String>,
    value: Option<String>,
    json: Option<String>,
    file_created: bool,
}

#[derive(Deserialize)]
struct WireBlock {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    file: String,
    manager: String,
    created: bool,
    hash: String,
}

#[derive(Deserialize)]
struct WireInclude {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    file: String,
    tool: String,
    path: Vec<String>,
    value: Option<String>,
    json: Option<String>,
    created: bool,
}

#[derive(Deserialize)]
struct WireRuntime {
    /// Keys Forge never writes: each is a problem (10.56).
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
    path: String,
}

/// The git hook Forge writes as an owned file (10.40), wherever the hooks directory is.
const COMMIT_HOOK: &str = "pre-commit";

fn is_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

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
            Err(
                e @ (PathError::NotRelative(_) | PathError::Segment(_) | PathError::Backslash(_)),
            ) => {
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
                self.problems
                    .push(format!("{at}: exactly one of value and json"));
                None
            }
        }
    }

    /// The settings files an entry of this store may be in.
    fn entry_files(&self) -> Vec<ArtifactPath> {
        match (self.bases.level(), self.audience) {
            (Level::User, _) => vec![self.bases.settings(SettingsFile::Settings)],
            (Level::Project, Audience::Shared) => {
                vec![
                    self.bases.settings(SettingsFile::Settings),
                    self.bases.settings(SettingsFile::Mcp),
                ]
            }
            (Level::Project, Audience::Machine) => vec![self.bases.settings(SettingsFile::Local)],
        }
    }

    /// Keys of a table Forge never writes.
    fn unknown(&mut self, at: &str, other: &BTreeMap<String, toml::Value>) {
        for k in other.keys() {
            self.problems.push(format!("{at}unknown key {k}"));
        }
    }

    /// 10.56: an owned file only where Forge writes one: inside a dot-directory of the base (`.claude/`, `.forge/`,
    /// a server's directory), a commit hook, or Claude Code's directory.
    fn owned_place(&mut self, path: &ArtifactPath) {
        let rel = path.rel();
        let in_dot_dir = rel.starts_with('.') && rel.contains('/');
        if self.bases.level() == Level::Project
            && path.root() == Root::Base
            && !in_dot_dir
            && path.name() != COMMIT_HOOK
        {
            self.problems
                .push(format!("{rel}: Forge writes no owned file there"));
        }
    }

    fn read(mut self, w: Wire) -> Result<Store, Vec<String>> {
        let mut out = Vec::new();
        self.unknown("", &w.other);
        for f in w.files {
            self.unknown(&format!("files {}: ", f.path), &f.other);
            if !is_hash(&f.hash) {
                self.problems
                    .push(format!("{}: hash is not a lowercase sha256", f.path));
            }
            if f.path == crate::place::SHARED_RECORD || f.path == crate::place::USER_RECORD {
                self.problems.push(format!(
                    "{}: Forge never writes a record as an owned file",
                    f.path
                ));
            }
            if let Some(path) = self.path(&f.path) {
                self.owned_place(&path);
                out.push(Recorded::File { path, hash: f.hash });
            }
        }
        let allowed = self.entry_files();
        for e in w.entries {
            let at = format!("{} {}", e.file, e.path.join("."));
            self.unknown(&format!("entries {at}: "), &e.other);
            let value = self.value(&at, e.value, e.json);
            if let (Some(file), Some(value)) = (self.path(&e.file), value) {
                if allowed.contains(&file) {
                    out.push(Recorded::Entry {
                        file,
                        key: KeyPath::new(e.path),
                        value,
                        file_created: e.file_created,
                    });
                } else {
                    self.problems
                        .push(format!("{}: Forge writes no settings entry there", e.file));
                }
            }
        }
        for b in w.blocks {
            self.unknown(&format!("blocks {}: ", b.file), &b.other);
            if !is_hash(&b.hash) {
                self.problems
                    .push(format!("{}: hash is not a lowercase sha256", b.file));
            }
            if let Some(file) = self.path(&b.file) {
                out.push(Recorded::Block {
                    file,
                    manager: b.manager,
                    created: b.created,
                    hash: b.hash,
                });
            }
        }
        for i in w.includes {
            let at = format!("{} {}", i.file, i.path.join("."));
            self.unknown(&format!("includes {at}: "), &i.other);
            let value = self.value(&at, i.value, i.json);
            if let (Some(file), Some(value)) = (self.path(&i.file), value) {
                out.push(Recorded::Include {
                    file,
                    tool: i.tool,
                    key: KeyPath::new(i.path),
                    value,
                    created: i.created,
                });
            }
        }
        for r in w.runtime {
            self.unknown(&format!("runtime {}: ", r.path), &r.other);
            if let Some(path) = self.path(&r.path) {
                out.push(Recorded::Runtime { path });
            }
        }
        if self.bases.level() == Level::User
            && out
                .iter()
                .any(|r| matches!(r, Recorded::Include { .. } | Recorded::Block { .. }))
        {
            self.problems
                .push("the user level writes no include or block".to_owned());
        }
        if !self.problems.is_empty() {
            return Err(self.problems);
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
        Ok((meta, out))
    }
}

/// One store as read: its version keys and tables, and its artifacts.
type Store = (Option<Meta>, Vec<Recorded>);

fn read_store(
    path: &Path,
    bases: &Bases,
    audience: Audience,
) -> Result<Option<Store>, RecordError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(RecordError::Unreadable {
                path: path.to_owned(),
                message: e.to_string(),
            });
        }
    };
    let wire: Wire = toml::from_str(&text).map_err(|e| RecordError::Unreadable {
        path: path.to_owned(),
        message: e.message().to_owned(),
    })?;
    let reader = Reader {
        bases,
        audience,
        problems: Vec::new(),
    };
    reader
        .read(wire)
        .map(Some)
        .map_err(|problems| RecordError::Refused {
            path: path.to_owned(),
            problems,
        })
}

/// Which records exist on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stores {
    /// Neither.
    None,
    /// Only the shared (or user) record.
    Shared,
    /// Only the machine record.
    Machine,
    /// Both.
    Both,
}

impl Record {
    /// Reads the level's records: the shared (or user) record, and the machine record at project level. A
    /// missing record reads as empty; [`Record::stores`] says which exist.
    pub fn read(bases: &Bases) -> Result<(Record, Stores), RecordError> {
        let shared_audience = match bases.level() {
            Level::Project => Audience::Shared,
            Level::User => Audience::Machine,
        };
        let mut record = Record::default();
        let shared = read_store(&bases.shared_record(), bases, shared_audience)?;
        let machine = match bases.machine_record() {
            Some(p) => read_store(p, bases, Audience::Machine)?,
            None => None,
        };
        let stores = match (shared.is_some(), machine.is_some()) {
            (false, false) => Stores::None,
            (true, false) => Stores::Shared,
            (false, true) => Stores::Machine,
            (true, true) => Stores::Both,
        };
        if let Some((meta, items)) = shared {
            record.meta = meta;
            record
                .items
                .extend(items.into_iter().map(|i| (shared_audience, i)));
        }
        if let Some((_, items)) = machine {
            record
                .items
                .extend(items.into_iter().map(|i| (Audience::Machine, i)));
        }
        Ok((record, stores))
    }

    /// The Forge version the shared record pins, if any.
    pub fn applied_with(&self) -> Option<&str> {
        self.meta.as_ref().map(|m| m.forge.as_str())
    }

    /// Whether it lists no artifact.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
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
                    self.items
                        .iter()
                        .filter(|(x, _)| *x == a)
                        .map(|(_, r)| r)
                        .collect()
                };
                (
                    render_store(self.meta.as_ref(), &of(Audience::Shared)),
                    render_store(None, &of(Audience::Machine)),
                )
            }
        }
    }
}

fn q(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

/// A key path as the record writes it: the list of its segments.
fn key_list(key: &KeyPath) -> String {
    let segs: Vec<String> = key.segments().iter().map(|s| q(s)).collect();
    format!("[{}]", segs.join(", "))
}

fn value_line(out: &mut String, v: &RecValue) {
    let _ = match v {
        RecValue::Str(s) => writeln!(out, "value = {}", q(s)),
        RecValue::Json(j) => writeln!(out, "json = {}", q(j)),
    };
}

fn table(out: &mut String, name: &str, m: &BTreeMap<String, String>) {
    if m.is_empty() {
        return;
    }
    let _ = writeln!(out, "\n[{name}]");
    for (k, v) in m {
        let _ = writeln!(out, "{} = {}", q(k), q(v));
    }
}

fn render_store(meta: Option<&Meta>, items: &[&Recorded]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut out = String::new();
    if let Some(m) = meta {
        let _ = writeln!(out, "{HEADER}");
        let _ = writeln!(out, "forge = {}", q(&m.forge));
        let _ = writeln!(out, "claude_code_min = {}", q(&m.claude_code_min));
        let _ = writeln!(out, "plan = {}", q(&m.plan));
        table(&mut out, "rules", &m.rules);
        table(&mut out, "capabilities", &m.capabilities);
        if !m.roles.is_empty() {
            let _ = writeln!(out, "\n[roles]");
            for (k, v) in &m.roles {
                let list: Vec<String> = v.iter().map(|p| q(p)).collect();
                let _ = writeln!(out, "{} = [{}]", q(k), list.join(", "));
            }
        }
        table(&mut out, "tools", &m.tools);
    } else {
        let _ = writeln!(out, "{HEADER}");
    }
    // Recorded's order is by kind, then path, then entry: the stable order 10's Formats asks for.
    for r in items {
        out.push('\n');
        match r {
            Recorded::File { path, hash } => {
                let _ = writeln!(
                    out,
                    "[[files]]\npath = {}\nhash = {}",
                    q(&path.recorded()),
                    q(hash)
                );
            }
            Recorded::Entry {
                file,
                key,
                value,
                file_created,
            } => {
                let _ = writeln!(
                    out,
                    "[[entries]]\nfile = {}\npath = {}",
                    q(&file.recorded()),
                    key_list(key)
                );
                value_line(&mut out, value);
                let _ = writeln!(out, "file_created = {file_created}");
            }
            Recorded::Block {
                file,
                manager,
                created,
                hash,
            } => {
                let _ = writeln!(
                    out,
                    "[[blocks]]\nfile = {}\nmanager = {}\ncreated = {created}\nhash = {}",
                    q(&file.recorded()),
                    q(manager),
                    q(hash)
                );
            }
            Recorded::Include {
                file,
                tool,
                key,
                value,
                created,
            } => {
                let _ = writeln!(
                    out,
                    "[[includes]]\nfile = {}\ntool = {}\npath = {}",
                    q(&file.recorded()),
                    q(tool),
                    key_list(key)
                );
                value_line(&mut out, value);
                let _ = writeln!(out, "created = {created}");
            }
            Recorded::Runtime { path } => {
                let _ = writeln!(out, "[[runtime]]\npath = {}", q(&path.recorded()));
            }
        }
    }
    Some(out)
}

//! Where artifacts live (spec 10 "Level"): a level's base (the repository root, or Claude Code's configuration
//! directory at user level), and Claude Code's configuration directory for the few machine files a project-level
//! apply puts there (the reviewer definition).

use std::fmt;
use std::path::{Path, PathBuf};

use forge_packs::model::items::Level;

/// Claude Code's configuration directory as records and messages write it.
pub const CLAUDE_PREFIX: &str = "~/.claude/";

/// What a path is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Root {
    /// The level's base.
    Base,
    /// Claude Code's configuration directory, when it is not the base (project level).
    Claude,
}

/// A path refused as an artifact path (10.56).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// Absolute, or empty.
    #[error("{0:?} is not a relative path")]
    NotRelative(String),
    /// A `.`, `..` or empty segment.
    #[error("{0:?} has a `.`, `..` or empty segment")]
    Segment(String),
    /// A backslash.
    #[error("{0:?} has a backslash")]
    Backslash(String),
}

/// A file or directory apply touches, relative to its root, `/`-separated, without `.`, `..` or empty segments.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArtifactPath {
    root: Root,
    rel: String,
}

fn check(rel: &str) -> Result<(), PathError> {
    if rel.is_empty() || rel.starts_with('/') {
        return Err(PathError::NotRelative(rel.to_owned()));
    }
    if rel.contains('\\') {
        return Err(PathError::Backslash(rel.to_owned()));
    }
    if rel
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(PathError::Segment(rel.to_owned()));
    }
    Ok(())
}

impl ArtifactPath {
    /// A path under the level's base.
    pub fn base(rel: &str) -> Result<ArtifactPath, PathError> {
        check(rel)?;
        Ok(ArtifactPath {
            root: Root::Base,
            rel: rel.to_owned(),
        })
    }

    /// What it is relative to.
    pub fn root(&self) -> Root {
        self.root
    }

    /// The relative path.
    pub fn rel(&self) -> &str {
        &self.rel
    }

    /// Whether it is `dir` or under it (same root).
    pub fn is_under(&self, root: Root, dir: &str) -> bool {
        self.root == root
            && (self.rel == dir
                || self
                    .rel
                    .strip_prefix(dir)
                    .is_some_and(|r| r.starts_with('/')))
    }

    /// The file name.
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }

    /// The form a record writes (10.71): relative to the base, or `~/.claude/<rel>`.
    pub fn recorded(&self) -> String {
        match self.root {
            Root::Base => self.rel.clone(),
            Root::Claude => format!("{CLAUDE_PREFIX}{}", self.rel),
        }
    }

    /// Reads a recorded path back.
    pub(crate) fn parse_recorded(s: &str, level: Level) -> Result<ArtifactPath, PathError> {
        match (s.strip_prefix(CLAUDE_PREFIX), level) {
            (Some(rel), Level::Project) => {
                check(rel)?;
                Ok(ArtifactPath {
                    root: Root::Claude,
                    rel: rel.to_owned(),
                })
            }
            _ => ArtifactPath::base(s),
        }
    }
}

impl fmt::Display for ArtifactPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.recorded())
    }
}

/// A key path into a structured file, as its segments (`[permissions, ask]`, `[enabledPlugins, <plugin id>]`, whose
/// segments may hold dots). Shown joined with dots, never parsed from that form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyPath(Vec<String>);

impl KeyPath {
    /// From its segments.
    pub fn new(segments: impl IntoIterator<Item = impl Into<String>>) -> KeyPath {
        KeyPath(segments.into_iter().map(Into::into).collect())
    }

    /// The segments.
    pub fn segments(&self) -> &[String] {
        &self.0
    }

    /// This path with one more segment.
    pub fn child(&self, segment: &str) -> KeyPath {
        let mut v = self.0.clone();
        v.push(segment.to_owned());
        KeyPath(v)
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("."))
    }
}

/// Which settings file of a level an entry goes to (10.20, 10.23, 10.32).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingsFile {
    /// `.claude/settings.json` (project) or `~/.claude/settings.json` (user).
    Settings,
    /// `.claude/settings.local.json` (project only).
    Local,
    /// `.mcp.json` (project only).
    Mcp,
}

/// The places of one level: its base, Claude Code's configuration directory, and its records.
#[derive(Debug, Clone)]
pub struct Bases {
    level: Level,
    base: PathBuf,
    claude: PathBuf,
    machine_record: Option<PathBuf>,
}

impl Bases {
    /// The project level of the repository at `root`; `claude` is `$CLAUDE_CONFIG_DIR` or `~/.claude`;
    /// `machine_record` is `<state>/<repo-id>/record.toml` (forge-core's `Home::machine_record`).
    pub fn project(root: PathBuf, claude: PathBuf, machine_record: PathBuf) -> Bases {
        Bases {
            level: Level::Project,
            base: root,
            claude,
            machine_record: Some(machine_record),
        }
    }

    /// The user level, based at Claude Code's configuration directory.
    pub fn user(claude: PathBuf) -> Bases {
        Bases {
            level: Level::User,
            base: claude.clone(),
            claude,
            machine_record: None,
        }
    }

    /// The level.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The base directory.
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// The absolute path of an artifact path.
    pub fn abs(&self, p: &ArtifactPath) -> PathBuf {
        match p.root {
            Root::Base => self.base.join(&p.rel),
            Root::Claude => self.claude.join(&p.rel),
        }
    }

    /// A path under Claude Code's configuration directory: under the base at user level.
    pub fn claude_path(&self, rel: &str) -> Result<ArtifactPath, PathError> {
        check(rel)?;
        let root = match self.level {
            Level::Project => Root::Claude,
            Level::User => Root::Base,
        };
        Ok(ArtifactPath {
            root,
            rel: rel.to_owned(),
        })
    }

    /// The shared record (`forge.lock`) at project level, the user record (`~/.claude/forge-user.lock`) at user level.
    pub fn shared_record(&self) -> PathBuf {
        match self.level {
            Level::Project => self.base.join(SHARED_RECORD),
            Level::User => self.base.join(USER_RECORD),
        }
    }

    /// The machine record; `None` at user level, where the user record holds every artifact.
    pub fn machine_record(&self) -> Option<&Path> {
        self.machine_record.as_deref()
    }

    /// A settings file of this level.
    pub fn settings(&self, which: SettingsFile) -> ArtifactPath {
        let rel = match (self.level, which) {
            (Level::User, _) => "settings.json",
            (Level::Project, SettingsFile::Settings) => ".claude/settings.json",
            (Level::Project, SettingsFile::Local) => ".claude/settings.local.json",
            (Level::Project, SettingsFile::Mcp) => ".mcp.json",
        };
        ArtifactPath {
            root: Root::Base,
            rel: rel.to_owned(),
        }
    }
}

/// The shared record's file name at a project's root.
pub const SHARED_RECORD: &str = "forge.lock";
/// The user record's file name in Claude Code's configuration directory.
pub const USER_RECORD: &str = "forge-user.lock";

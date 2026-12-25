//! Identifiers: validated once at the edge, then cheap to clone (`Arc<str>`) and impossible to get wrong.
//!
//! Two shapes come from the pack layout (spec 02): an id **path** (`python/django`, `python/django/no-raw-sql`)
//! whose segments each match `^[a-z][a-z0-9-]*$`, and a single **segment** (a tool id, a role name, a command model
//! id: a file stem). A third shape, the **path component** (spec 12), guards every name from outside that becomes
//! a directory or file name under the cache or state root.

use std::borrow::Borrow;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize, Serializer};

use crate::version::Version;

/// What kind of identifier failed to parse; named in the error so the person knows which field is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
pub enum IdKind {
    /// A pack id.
    #[strum(to_string = "pack id")]
    Pack,
    /// A rule or policy id (one namespace, spec 02).
    #[strum(to_string = "rule id")]
    Rule,
    /// A capability id.
    #[strum(to_string = "capability id")]
    Capability,
    /// A catalogue id.
    #[strum(to_string = "catalogue id")]
    Catalogue,
    /// A setup id.
    #[strum(to_string = "setup id")]
    Setup,
    /// A tool id.
    #[strum(to_string = "tool id")]
    Tool,
    /// A file role's name.
    #[strum(to_string = "role name")]
    Role,
    /// A command model's id.
    #[strum(to_string = "command id")]
    Command,
    /// A fact's name (`python.pm`).
    #[strum(to_string = "fact name")]
    Fact,
    /// An ecosystem's id (`pypi`).
    #[strum(to_string = "ecosystem id")]
    Ecosystem,
    /// A language's name (`python`).
    #[strum(to_string = "language name")]
    Language,
    /// A data name (the stem of `data/<name>.yaml`).
    #[strum(to_string = "data name")]
    Data,
    /// A code entry's name.
    #[strum(to_string = "code name")]
    Code,
    /// A tool operation's name (`lint`, `format-check`).
    #[strum(to_string = "operation name")]
    Operation,
    /// A setup action's `id`.
    #[strum(to_string = "setup action id")]
    Action,
    /// A dependency source's `name`.
    #[strum(to_string = "dependency source name")]
    DependencySource,
    /// A session id.
    #[strum(to_string = "session id")]
    Session,
    /// A release version used as a path component.
    #[strum(to_string = "version")]
    ReleaseVersion,
    /// Any other name used as a path component.
    #[strum(to_string = "name")]
    PathComponent,
}

/// Why a string is not a valid identifier of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdProblem {
    /// The string (or one of its `/` segments) is empty.
    Empty,
    /// A segment does not match `^[a-z][a-z0-9-]*$`.
    Segment,
    /// A `.`-separated part does not match `^[a-z][a-z0-9-]*$`.
    Part,
    /// The id must be one segment and holds a `/`.
    NotOneSegment,
    /// A path component is not 1 to 128 bytes of `[A-Za-z0-9._+-]` starting with a letter or digit.
    Component,
    /// A session id is not 1 to 128 bytes of `[A-Za-z0-9_-]`.
    Session,
    /// A release version is not an exact semver version.
    NotExact,
}

impl fmt::Display for IdProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IdProblem::Empty => "it is empty or has an empty segment",
            IdProblem::Segment => "each segment must match [a-z][a-z0-9-]*",
            IdProblem::Part => "each '.'-separated part must match [a-z][a-z0-9-]*",
            IdProblem::NotOneSegment => "it must be one segment, without '/'",
            IdProblem::Component => "it must be 1 to 128 characters of [A-Za-z0-9._+-] starting with a letter or digit",
            IdProblem::Session => "it must be 1 to 128 characters of [A-Za-z0-9_-]",
            IdProblem::NotExact => "it must be an exact version like 1.2.3",
        })
    }
}

/// A string refused as an identifier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {kind} {value:?}: {problem}")]
pub struct IdError {
    /// What the string was meant to be.
    pub kind: IdKind,
    /// The refused string.
    pub value: String,
    /// What is wrong with it.
    pub problem: IdProblem,
}

/// Whether `s` matches `^[a-z][a-z0-9-]*$` (02.6).
pub fn is_segment(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn check_path(kind: IdKind, s: &str) -> Result<(), IdError> {
    let err = |problem| IdError { kind, value: s.to_owned(), problem };
    if s.is_empty() || s.split('/').any(str::is_empty) {
        return Err(err(IdProblem::Empty));
    }
    if s.split('/').all(is_segment) { Ok(()) } else { Err(err(IdProblem::Segment)) }
}

fn check_segment(kind: IdKind, s: &str) -> Result<(), IdError> {
    let err = |problem| IdError { kind, value: s.to_owned(), problem };
    if s.is_empty() {
        Err(err(IdProblem::Empty))
    } else if s.contains('/') {
        Err(err(IdProblem::NotOneSegment))
    } else if is_segment(s) {
        Ok(())
    } else {
        Err(err(IdProblem::Segment))
    }
}

fn check_dotted(kind: IdKind, s: &str) -> Result<(), IdError> {
    let ok = s.split('.').all(is_segment);
    if ok { Ok(()) } else { Err(IdError { kind, value: s.to_owned(), problem: IdProblem::Part }) }
}

/// Whether `c` is kept in a component made of an id the host gives ([`path_component`]).
fn is_host_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_')
}

/// An id the host gives (a session's, a call's, an agent's) as one path component that cannot leave its directory
/// (09.105): its first 120 characters, those outside `[A-Za-z0-9_-]` replaced by `_`; `None` for an empty one.
pub fn path_component(s: &str) -> Option<String> {
    let out: String = s.chars().take(120).map(|c| if is_host_char(c) { c } else { '_' }).collect();
    (!out.is_empty()).then_some(out)
}

/// 12.46: a session id is 1 to 128 bytes of `[A-Za-z0-9_-]`.
fn check_session(s: &str) -> Result<(), IdError> {
    let ok = !s.is_empty() && s.len() <= 128 && s.chars().all(is_host_char);
    if ok { Ok(()) } else { Err(IdError { kind: IdKind::Session, value: s.to_owned(), problem: IdProblem::Session }) }
}

/// 12.46: 1 to 128 bytes of `[A-Za-z0-9._+-]`, starting with a letter or digit.
fn check_component(kind: IdKind, s: &str) -> Result<(), IdError> {
    let b = s.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'+' | b'-' | b'.'));
    if ok { Ok(()) } else { Err(IdError { kind, value: s.to_owned(), problem: IdProblem::Component }) }
}

/// Whether the id `id` (a pack's or an item's) is `of` or under it: `of` names a pack's subtree (`python` holds
/// `python/django` and `python/ruff`, not `pythonic`).
pub fn within(id: &str, of: &str) -> bool {
    id.strip_prefix(of).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Puts items in the order the agent is given them (05.50): by owning pack, a project's own items first, then by id.
pub fn in_pack_order<T>(items: &mut [T], id: impl Fn(&T) -> &str) {
    items.sort_by_cached_key(|t| {
        let id = id(t);
        (id.rsplit_once('/').map(|(pack, _)| pack.to_owned()), id.to_owned())
    });
}

/// The names the agent uses for the active capabilities and catalogues, all together (05.57, 05.100): the last segment
/// of an id when no other of them has it, else the whole id. Holds their ids.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentNames(Vec<String>);

impl AgentNames {
    /// The names of the items with these ids.
    pub fn of<S: Into<String>>(ids: impl IntoIterator<Item = S>) -> AgentNames {
        AgentNames(ids.into_iter().map(Into::into).collect())
    }

    /// The name of the item `id`.
    pub fn name<'i>(&self, id: &'i str) -> &'i str {
        let short = last_segment(id);
        let shared = self.0.iter().any(|other| other != id && last_segment(other) == short);
        if shared { id } else { short }
    }

    /// The id of the item `name` names: its whole id, or its name; `None` when it names none, or several.
    pub fn id(&self, name: &str) -> Option<&str> {
        self.0.iter().map(String::as_str).find(|id| *id == name || self.name(id) == name)
    }
}

/// The last segment of an id.
fn last_segment(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $kind:expr, $check:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(Arc<str>);

        impl $name {
            /// Parses and validates the identifier.
            pub fn parse(s: &str) -> Result<Self, IdError> {
                let check: fn(&str) -> Result<(), IdError> = $check;
                check(s)?;
                Ok(Self(Arc::from(s)))
            }

            /// The identifier as written.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = IdError;
            fn try_from(s: String) -> Result<Self, IdError> {
                Self::parse(&s)
            }
        }

        impl std::str::FromStr for $name {
            type Err = IdError;
            fn from_str(s: &str) -> Result<Self, IdError> {
                Self::parse(s)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&self.0)
            }
        }
    };
}

/// Methods shared by the path-shaped ids.
macro_rules! path_methods {
    ($name:ident) => {
        impl $name {
            /// The `/`-separated segments.
            pub fn segments(&self) -> impl Iterator<Item = &str> {
                self.0.split('/')
            }

            /// The last segment (a pack's own name, an item's file stem).
            pub fn last(&self) -> &str {
                self.0.rsplit('/').next().unwrap_or(&self.0)
            }
        }
    };
}

/// Methods of the item ids: `<pack id>/<file stem>`, or a bare name for a project-owned item (spec 02).
macro_rules! item_methods {
    ($name:ident) => {
        impl $name {
            /// The pack the id places the item in; `None` for a project-owned item (one segment).
            pub fn pack(&self) -> Option<PackId> {
                let (pack, _) = self.0.rsplit_once('/')?;
                Some(PackId(Arc::from(pack)))
            }

            /// The item's file stem.
            pub fn stem(&self) -> &str {
                self.last()
            }
        }
    };
}

id_type!(
    /// A pack's id: its directory path under `packs/` or `.forge/packs/` (`python/django`, spec 02).
    PackId,
    IdKind::Pack,
    |s| check_path(IdKind::Pack, s)
);
path_methods!(PackId);

impl PackId {
    /// Whether this is a root pack (one segment).
    pub fn is_root(&self) -> bool {
        !self.0.contains('/')
    }

    /// The root pack it is under; itself for a root pack.
    pub fn root(&self) -> PackId {
        self.ancestors().last().unwrap_or_else(|| self.clone())
    }

    /// The parent pack's id; `None` for a root pack.
    pub fn parent(&self) -> Option<PackId> {
        let (parent, _) = self.0.rsplit_once('/')?;
        Some(PackId(Arc::from(parent)))
    }

    /// The parent chain, nearest first, ending at the root pack (spec 01 glossary).
    pub fn ancestors(&self) -> impl Iterator<Item = PackId> + '_ {
        std::iter::successors(self.parent(), PackId::parent)
    }

    /// Whether `self` is `other` or one of its descendants.
    pub fn is_within(&self, other: &PackId) -> bool {
        within(&self.0, &other.0)
    }

    /// The child pack `name` of this pack.
    pub fn child(&self, name: &str) -> Result<PackId, IdError> {
        PackId::parse(&format!("{self}/{name}"))
    }
}

id_type!(
    /// A rule's or policy's id (`python/django/no-raw-sql`); rules and policies share this namespace (spec 02).
    RuleId,
    IdKind::Rule,
    |s| check_path(IdKind::Rule, s)
);
path_methods!(RuleId);
item_methods!(RuleId);

id_type!(
    /// A capability's id (`<pack id>/<file stem>`).
    CapabilityId,
    IdKind::Capability,
    |s| check_path(IdKind::Capability, s)
);
path_methods!(CapabilityId);
item_methods!(CapabilityId);

id_type!(
    /// A catalogue's id (`<pack id>/<file stem>`).
    CatalogueId,
    IdKind::Catalogue,
    |s| check_path(IdKind::Catalogue, s)
);
path_methods!(CatalogueId);
item_methods!(CatalogueId);

id_type!(
    /// A setup's id (`<pack id>/<directory name>`).
    SetupId,
    IdKind::Setup,
    |s| check_path(IdKind::Setup, s)
);
path_methods!(SetupId);
item_methods!(SetupId);

id_type!(
    /// A fact's name: `.`-separated segments (`python.pm`, `db.url`), declared once by an `ecosystem.yaml`.
    FactName,
    IdKind::Fact,
    |s| check_dotted(IdKind::Fact, s)
);

id_type!(
    /// An ecosystem's id (`pypi`, `npm`), declared once by an `ecosystem.yaml`.
    EcosystemId,
    IdKind::Ecosystem,
    |s| check_segment(IdKind::Ecosystem, s)
);

id_type!(
    /// A language's name (`python`, `typescript`), declared once by an `ecosystem.yaml`.
    LanguageId,
    IdKind::Language,
    |s| check_segment(IdKind::Language, s)
);

id_type!(
    /// A data name: the stem of `data/<name>.yaml` (spec 02).
    DataName,
    IdKind::Data,
    |s| check_segment(IdKind::Data, s)
);

id_type!(
    /// A code entry's name, unique per code kind across packs (spec 02.41).
    CodeName,
    IdKind::Code,
    |s| check_segment(IdKind::Code, s)
);

id_type!(
    /// A tool operation's name (`lint`, `format-check`), declared in its tool's `operations`.
    OpName,
    IdKind::Operation,
    |s| check_segment(IdKind::Operation, s)
);

id_type!(
    /// A setup action's `id`, named by a later action's `after` and by a `settings` enforcement's `new_file_gets`.
    ActionId,
    IdKind::Action,
    |s| check_segment(IdKind::Action, s)
);

id_type!(
    /// A dependency source's `name`, which `dep` atoms use (spec 03).
    SourceName,
    IdKind::DependencySource,
    |s| check_segment(IdKind::DependencySource, s)
);

id_type!(
    /// A tool's id: the stem of its `tools/<tool>.yaml`, unique across loaded packs (spec 02).
    ToolId,
    IdKind::Tool,
    |s| check_segment(IdKind::Tool, s)
);

id_type!(
    /// A file role's name: the stem of its `roles/<name>.yaml`, written `@<name>` where roles are referenced.
    RoleName,
    IdKind::Role,
    |s| check_segment(IdKind::Role, s)
);

id_type!(
    /// A command model's id: the stem of its `commands/<cmd>.yaml`.
    CommandId,
    IdKind::Command,
    |s| check_segment(IdKind::Command, s)
);

id_type!(
    /// A Claude Code session id, safe as a directory name (09.105, 12.46).
    SessionId,
    IdKind::Session,
    check_session
);

impl SessionId {
    /// The session of the id Claude Code gives, made a [`path_component`]; `default` when it gives none (09.105).
    pub fn of(id: Option<&str>) -> SessionId {
        SessionId(id.and_then(path_component).as_deref().unwrap_or("default").into())
    }
}

/// The version of this Forge build ([`crate::FORGE_VERSION`]), as a lock pins one.
pub static THIS_RELEASE: std::sync::LazyLock<ReleaseVersion> = std::sync::LazyLock::new(|| {
    ReleaseVersion::parse(crate::FORGE_VERSION).expect("the workspace's version is exact: every apply pins it")
});

/// An exact release version (of Forge or a tool): `MAJOR.MINOR.PATCH[-pre][+build]` as semver 2.0.0 writes it, used
/// as a file or directory name (spec 12) and compared as a version. A range, a `v` prefix or a missing part is refused.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct ReleaseVersion(Arc<(Box<str>, Version)>);

impl ReleaseVersion {
    /// Parses an exact version.
    pub fn parse(s: &str) -> Result<Self, IdError> {
        check_component(IdKind::ReleaseVersion, s)?;
        match Version::parse(s) {
            Ok(version) if version.to_string() == s => Ok(ReleaseVersion(Arc::new((s.into(), version)))),
            _ => Err(IdError { kind: IdKind::ReleaseVersion, value: s.to_owned(), problem: IdProblem::NotExact }),
        }
    }

    /// The version as written.
    pub fn as_str(&self) -> &str {
        &self.0.0
    }

    /// The version, for comparing.
    pub fn version(&self) -> &Version {
        &self.0.1
    }
}

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for ReleaseVersion {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        Self::parse(&s)
    }
}

impl Serialize for ReleaseVersion {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

id_type!(
    /// Any other name from outside that becomes a path component under the cache or state root (spec 12).
    PathComponent,
    IdKind::PathComponent,
    |s| check_component(IdKind::PathComponent, s)
);

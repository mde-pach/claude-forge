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

/// A string refused as an identifier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {kind} {value:?}: {problem}")]
pub struct IdError {
    /// What the string was meant to be.
    pub kind: &'static str,
    /// The refused string.
    pub value: String,
    /// What is wrong with it.
    pub problem: &'static str,
}

/// What is wrong with an id that is empty, or has an empty segment.
const EMPTY: &str = "it is empty or has an empty segment";

/// What is wrong with an id whose segment is not one.
const SEGMENT: &str = "each segment must match [a-z][a-z0-9-]*";

/// Whether `s` matches `^[a-z][a-z0-9-]*$` (02.6).
pub fn is_segment(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn check_path(kind: &'static str, s: &str) -> Result<(), IdError> {
    let err = |problem| IdError { kind, value: s.to_owned(), problem };
    if s.is_empty() || s.split('/').any(str::is_empty) {
        return Err(err(EMPTY));
    }
    if s.split('/').all(is_segment) { Ok(()) } else { Err(err(SEGMENT)) }
}

fn check_segment(kind: &'static str, s: &str) -> Result<(), IdError> {
    let err = |problem| IdError { kind, value: s.to_owned(), problem };
    if s.is_empty() {
        Err(err(EMPTY))
    } else if s.contains('/') {
        Err(err("it must be one segment, without '/'"))
    } else if is_segment(s) {
        Ok(())
    } else {
        Err(err(SEGMENT))
    }
}

fn check_dotted(kind: &'static str, s: &str) -> Result<(), IdError> {
    let ok = s.split('.').all(is_segment);
    if ok {
        Ok(())
    } else {
        Err(IdError { kind, value: s.to_owned(), problem: "each '.'-separated part must match [a-z][a-z0-9-]*" })
    }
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
fn check_session(kind: &'static str, s: &str) -> Result<(), IdError> {
    let ok = !s.is_empty() && s.len() <= 128 && s.chars().all(is_host_char);
    if ok {
        Ok(())
    } else {
        Err(IdError { kind, value: s.to_owned(), problem: "it must be 1 to 128 characters of [A-Za-z0-9_-]" })
    }
}

/// 12.46: 1 to 128 bytes of `[A-Za-z0-9._+-]`, starting with a letter or digit.
fn check_component(kind: &'static str, s: &str) -> Result<(), IdError> {
    let b = s.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'+' | b'-' | b'.'));
    if ok {
        Ok(())
    } else {
        Err(IdError {
            kind,
            value: s.to_owned(),
            problem: "it must be 1 to 128 characters of [A-Za-z0-9._+-] starting with a letter or digit",
        })
    }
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

/// The id types: each one's name, the words its error calls it by, and the check of its text.
macro_rules! id_types {
    ($($(#[$doc:meta])* $name:ident, $kind:literal, $check:expr;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(Arc<str>);

        impl $name {
            /// Parses and validates the identifier.
            pub fn parse(s: &str) -> Result<Self, IdError> {
                $check($kind, s)?;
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
    )*};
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
        }
    };
}

id_types! {
    /// A pack's id: its directory path under `packs/` or `.forge/packs/` (`python/django`, spec 02).
    PackId, "pack id", check_path;
    /// A rule's or policy's id (`python/django/no-raw-sql`); rules and policies share this namespace (spec 02).
    RuleId, "rule id", check_path;
    /// A capability's id (`<pack id>/<file stem>`).
    CapabilityId, "capability id", check_path;
    /// A catalogue's id (`<pack id>/<file stem>`).
    CatalogueId, "catalogue id", check_path;
    /// A setup's id (`<pack id>/<directory name>`).
    SetupId, "setup id", check_path;
    /// A fact's name: `.`-separated segments (`python.pm`, `db.url`), declared once by an `ecosystem.yaml`.
    FactName, "fact name", check_dotted;
    /// An ecosystem's id (`pypi`, `npm`), declared once by an `ecosystem.yaml`.
    EcosystemId, "ecosystem id", check_segment;
    /// A language's name (`python`, `typescript`), declared once by an `ecosystem.yaml`.
    LanguageId, "language name", check_segment;
    /// A data name: the stem of `data/<name>.yaml` (spec 02).
    DataName, "data name", check_segment;
    /// A code entry's name, unique per code kind across packs (spec 02.41).
    CodeName, "code name", check_segment;
    /// A tool operation's name (`lint`, `format-check`), declared in its tool's `operations`.
    OpName, "operation name", check_segment;
    /// A setup action's `id`, named by a later action's `after` and by a `settings` enforcement's `new_file_gets`.
    ActionId, "setup action id", check_segment;
    /// A dependency source's `name`, which `dep` atoms use (spec 03).
    SourceName, "dependency source name", check_segment;
    /// A tool's id: the stem of its `tools/<tool>.yaml`, unique across loaded packs (spec 02).
    ToolId, "tool id", check_segment;
    /// A file role's name: the stem of its `roles/<name>.yaml`, written `@<name>` where roles are referenced.
    RoleName, "role name", check_segment;
    /// A command model's id: the stem of its `commands/<cmd>.yaml`.
    CommandId, "command id", check_segment;
    /// A Claude Code session id, safe as a directory name (09.105, 12.46).
    SessionId, "session id", check_session;
    /// Any other name from outside that becomes a path component under the cache or state root (spec 12).
    PathComponent, "name", check_component;
}

path_methods!(PackId);
path_methods!(RuleId);
path_methods!(CapabilityId);
path_methods!(CatalogueId);
path_methods!(SetupId);
item_methods!(RuleId);
item_methods!(CapabilityId);
item_methods!(CatalogueId);
item_methods!(SetupId);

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
}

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
        let kind = "version";
        check_component(kind, s)?;
        match Version::parse(s) {
            Ok(version) if version.to_string() == s => Ok(ReleaseVersion(Arc::new((s.into(), version)))),
            _ => Err(IdError { kind, value: s.to_owned(), problem: "it must be an exact version like 1.2.3" }),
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

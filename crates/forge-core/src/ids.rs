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

/// What kind of identifier failed to parse; named in the error so the person knows which field is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdKind {
    /// A pack id.
    Pack,
    /// A rule or policy id (one namespace, spec 02).
    Rule,
    /// A capability id.
    Capability,
    /// A setup id.
    Setup,
    /// A tool id.
    Tool,
    /// A file role's name.
    Role,
    /// A command model's id.
    Command,
    /// A session id.
    Session,
    /// A release version used as a path component.
    ReleaseVersion,
    /// Any other name used as a path component.
    PathComponent,
}

impl IdKind {
    fn label(self) -> &'static str {
        match self {
            IdKind::Pack => "pack id",
            IdKind::Rule => "rule id",
            IdKind::Capability => "capability id",
            IdKind::Setup => "setup id",
            IdKind::Tool => "tool id",
            IdKind::Role => "role name",
            IdKind::Command => "command id",
            IdKind::Session => "session id",
            IdKind::ReleaseVersion => "version",
            IdKind::PathComponent => "name",
        }
    }
}

impl fmt::Display for IdKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Why a string is not a valid identifier of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdProblem {
    /// The string (or one of its `/` segments) is empty.
    Empty,
    /// A segment does not match `^[a-z][a-z0-9-]*$`.
    Segment,
    /// The id must be one segment and holds a `/`.
    NotOneSegment,
    /// A path component is not 1 to 128 bytes of `[A-Za-z0-9._+-]` starting with a letter or digit.
    Component,
}

impl fmt::Display for IdProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IdProblem::Empty => "it is empty or has an empty segment",
            IdProblem::Segment => "each segment must match [a-z][a-z0-9-]*",
            IdProblem::NotOneSegment => "it must be one segment, without '/'",
            IdProblem::Component => {
                "it must be 1 to 128 characters of [A-Za-z0-9._+-] starting with a letter or digit"
            }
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

fn is_segment(s: &str) -> bool {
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

/// Spec 12: 1 to 128 bytes of `[A-Za-z0-9_+-]` (and `.` when `allow_dot`), starting with a letter or digit.
fn check_component(kind: IdKind, s: &str, allow_dot: bool) -> Result<(), IdError> {
    let b = s.as_bytes();
    let ok = !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, b'_' | b'+' | b'-') || (allow_dot && *c == b'.')
        });
    if ok {
        Ok(())
    } else {
        Err(IdError { kind, value: s.to_owned(), problem: IdProblem::Component })
    }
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
            /// The id of item `stem` of `pack`.
            pub fn in_pack(pack: &PackId, stem: &str) -> Result<Self, IdError> {
                Self::parse(&format!("{pack}/{stem}"))
            }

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
        self.0.len() >= other.0.len()
            && self.0.starts_with(&*other.0)
            && (self.0.len() == other.0.len() || self.0.as_bytes()[other.0.len()] == b'/')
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
    /// A setup's id (`<pack id>/<directory name>`).
    SetupId,
    IdKind::Setup,
    |s| check_path(IdKind::Setup, s)
);
path_methods!(SetupId);
item_methods!(SetupId);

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
    /// A Claude Code session id, safe as a directory name (spec 12: no `.`).
    SessionId,
    IdKind::Session,
    |s| check_component(IdKind::Session, s, false)
);

id_type!(
    /// A release version (of Forge or a tool) used as a file or directory name (spec 12).
    ReleaseVersion,
    IdKind::ReleaseVersion,
    |s| check_component(IdKind::ReleaseVersion, s, true)
);

id_type!(
    /// Any other name from outside that becomes a path component under the cache or state root (spec 12).
    PathComponent,
    IdKind::PathComponent,
    |s| check_component(IdKind::PathComponent, s, true)
);

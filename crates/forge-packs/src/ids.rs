//! The names packs give that forge-core does not define: facts, ecosystems, languages, data, code entries, tool
//! operations, setup actions and dependency sources. Validated once at load, then cheap to clone (`Arc<str>`).
//!
//! The ids of chapter 02 (packs, rules and policies, capabilities, setups, tools, roles, command models) are
//! forge-core's and are re-exported here, so a consumer names every id through this crate.

use std::borrow::Borrow;
use std::fmt;
use std::sync::Arc;

pub use forge_core::ids::{CapabilityId, CommandId, IdError, PackId, RoleName, RuleId, SetupId, ToolId};

/// What kind of pack name failed to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    /// A fact's name (`python.pm`).
    Fact,
    /// An ecosystem's id (`pypi`).
    Ecosystem,
    /// A language's name (`python`).
    Language,
    /// A data name (the stem of `data/<name>.yaml`).
    Data,
    /// A code entry's name.
    Code,
    /// A tool operation's name (`lint`, `format-check`).
    Operation,
    /// A setup action's `id`.
    Action,
    /// A dependency source's `name`.
    DependencySource,
}

impl fmt::Display for NameKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NameKind::Fact => "fact name",
            NameKind::Ecosystem => "ecosystem id",
            NameKind::Language => "language name",
            NameKind::Data => "data name",
            NameKind::Code => "code name",
            NameKind::Operation => "operation name",
            NameKind::Action => "setup action id",
            NameKind::DependencySource => "dependency source name",
        })
    }
}

/// A string refused as a pack name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {kind} {value:?}: {}", if *.dotted { "each '.'-separated part must match [a-z][a-z0-9-]*" } else { "it must match [a-z][a-z0-9-]*" })]
pub struct NameError {
    /// What the string was meant to be.
    pub kind: NameKind,
    /// The refused string.
    pub value: String,
    /// Whether the name may hold `.`-separated parts.
    pub dotted: bool,
}

/// Whether `s` matches `^[a-z][a-z0-9-]*$` (spec 02.6).
pub(crate) fn is_segment(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

macro_rules! name_type {
    ($(#[$doc:meta])* $name:ident, $kind:expr, dotted = $dotted:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Arc<str>);

        impl $name {
            /// Parses and validates the name.
            pub fn parse(s: &str) -> Result<Self, NameError> {
                let ok = if $dotted { s.split('.').all(is_segment) } else { is_segment(s) };
                if ok {
                    Ok(Self(Arc::from(s)))
                } else {
                    Err(NameError { kind: $kind, value: s.to_owned(), dotted: $dotted })
                }
            }

            /// The name as written.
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
    };
}

name_type!(
    /// A fact's name: `.`-separated segments (`python.pm`, `db.url`), declared once by an `ecosystem.yaml`.
    FactName,
    NameKind::Fact,
    dotted = true
);
name_type!(
    /// An ecosystem's id (`pypi`, `npm`), declared once by an `ecosystem.yaml`.
    EcosystemId,
    NameKind::Ecosystem,
    dotted = false
);
name_type!(
    /// A language's name (`python`, `typescript`), declared once by an `ecosystem.yaml`.
    LanguageId,
    NameKind::Language,
    dotted = false
);
name_type!(
    /// A data name: the stem of `data/<name>.yaml` (spec 02).
    DataName,
    NameKind::Data,
    dotted = false
);
name_type!(
    /// A code entry's name, unique per code kind across packs (spec 02.41).
    CodeName,
    NameKind::Code,
    dotted = false
);
name_type!(
    /// A tool operation's name (`lint`, `format-check`), declared in its tool's `operations`.
    OpName,
    NameKind::Operation,
    dotted = false
);
name_type!(
    /// A setup action's `id`, named by a later action's `after` and by a `keys` enforcement's `setup`.
    ActionId,
    NameKind::Action,
    dotted = false
);
name_type!(
    /// A dependency source's `name`, which `declares` atoms use (spec 03).
    SourceName,
    NameKind::DependencySource,
    dotted = false
);

/// Any item a decision applies to, or a pack whose entry decides its items (spec 07): one namespace in
/// `forge.yaml`'s `decisions`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Decidable {
    /// A pack: its entry decides its items and those of the packs nested under it (07.11).
    Pack(PackId),
    /// A rule or a policy.
    Rule(RuleId),
    /// A capability.
    Capability(CapabilityId),
    /// A setup.
    Setup(SetupId),
}

impl Decidable {
    /// The id as written in `forge.yaml`.
    pub fn as_str(&self) -> &str {
        match self {
            Decidable::Pack(id) => id.as_str(),
            Decidable::Rule(id) => id.as_str(),
            Decidable::Capability(id) => id.as_str(),
            Decidable::Setup(id) => id.as_str(),
        }
    }
}

impl fmt::Display for Decidable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

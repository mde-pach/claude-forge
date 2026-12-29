//! The words of a tool's operations (spec 06 `operations.<op>.args`, 06.38), and what they and the tool's other
//! templates name: the values the tool has in a unit (06.150).

use std::borrow::Cow;

use forge_core::holes;
use forge_core::keypath::KeyPath;
use forge_core::template::{Hole, Template};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::model::support::ENVIRONMENT_VALUE;

holes! {
    /// What the words that switch codes on name (`select`).
    pub SelectHole {
        /// The codes, with commas between.
        Codes,
    }
}

/// One word of an operation's template.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(with = "String", inline, description = "")]
pub enum Word {
    /// `{args}`: the caller's remaining arguments, each a word.
    Args,
    /// `{files}`: the files, each a word.
    Files,
    /// `{name:--flag}`: each item of a value, the flag before it.
    Flagged {
        /// The value's name.
        name: String,
        /// The flag.
        flag: String,
    },
    /// `{unset.<keys>:<word>}`: a word given only where the unit's configuration of the tool sets none of the keys.
    Unset {
        /// The keys, among the tool's settings.
        keys: KeyPath,
        /// The word.
        word: String,
    },
    /// `{config|<ours>}`, `{<name>|<ours>}`: the project's file, else the one Forge prepared.
    Theirs {
        /// The names of the project's file, the first there is; `config` is its configuration of the tool.
        names: Vec<String>,
        /// The file among those the operation `prepares`.
        ours: String,
    },
    /// Any other word; a word that is only a value's name gives each of its items.
    Text(Template<OpHole>),
}

/// The name of the project's configuration of the tool, among those of a [`Word::Theirs`].
pub const CONFIG: &str = "config";

/// What starts the name of a word the project's configuration can make useless ([`Word::Unset`]).
const UNSET: &str = "unset.";

impl<'de> Deserialize<'de> for Word {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Word, D::Error> {
        let text = String::deserialize(d)?;
        let whole = text.strip_prefix('{').and_then(|r| r.strip_suffix('}')).filter(|n| !n.contains(['{', '}']));
        Ok(match (whole, whole.and_then(|w| w.split_once(':'))) {
            (Some("args"), _) => Word::Args,
            (Some("files"), _) => Word::Files,
            (_, Some((name, word))) if name.starts_with(UNSET) => Word::Unset {
                keys: KeyPath::parse(&name[UNSET.len()..]).map_err(serde::de::Error::custom)?,
                word: word.to_owned(),
            },
            (_, Some((name, flag))) => Word::Flagged { name: name.to_owned(), flag: flag.to_owned() },
            (Some(either), None) if either.contains('|') => {
                let mut names: Vec<String> = either.split('|').map(str::to_owned).collect();
                Word::Theirs { ours: names.pop().unwrap_or_default(), names }
            }
            _ => Word::Text(Template::parse(&text).map_err(serde::de::Error::custom)?),
        })
    }
}

impl Word {
    /// The names between its braces.
    pub(crate) fn names(&self) -> Vec<Cow<'_, str>> {
        match self {
            Word::Args => vec!["args".into()],
            Word::Files => vec!["files".into()],
            Word::Unset { .. } | Word::Theirs { .. } => Vec::new(),
            Word::Flagged { name, .. } => vec![name.into()],
            Word::Text(t) => t.holes().map(OpHole::name).collect(),
        }
    }

    /// Whether it is a word as written: no placeholder.
    pub fn literal(&self) -> Option<String> {
        match self {
            Word::Text(t) if t.holes().next().is_none() => Some(t.to_string()),
            _ => None,
        }
    }
}

/// What a word of an operation names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpHole {
    /// `{1}`…: the call's positional argument, from 1.
    Param(u32),
    /// The file.
    File,
    /// The change's base copy.
    Base,
    /// The run's scratch directory.
    Scratch,
    /// The run's cache directory.
    Cache,
    /// The directory the operation runs in.
    Dir,
    /// The calling rule's state directory (04.131).
    StateDir,
    /// A value of the tool ([`crate::model::support::Tool::is_value`]).
    Named(String),
}

impl OpHole {
    fn name(&self) -> Cow<'_, str> {
        match self {
            OpHole::Param(n) => n.to_string().into(),
            OpHole::File => "file".into(),
            OpHole::Base => "base".into(),
            OpHole::Scratch => "scratch".into(),
            OpHole::Cache => "cache".into(),
            OpHole::Dir => "dir".into(),
            OpHole::StateDir => "state_dir".into(),
            OpHole::Named(n) => n.into(),
        }
    }
}

impl Hole for OpHole {
    fn parse(name: &str) -> Result<OpHole, String> {
        Ok(match name {
            "args" | "files" => return Err("it stands for words, so it is a whole word".to_owned()),
            "file" => OpHole::File,
            "base" => OpHole::Base,
            "scratch" => OpHole::Scratch,
            "cache" => OpHole::Cache,
            "dir" => OpHole::Dir,
            "state_dir" => OpHole::StateDir,
            n if n.contains(':') => return Err("a value with its flag is a whole word".to_owned()),
            n => match n.parse::<u32>() {
                Ok(k) if k >= 1 => OpHole::Param(k),
                _ => OpHole::Named(n.to_owned()),
            },
        })
    }

    /// What no name is: a program the tool is given (`jsonpath={.items}`).
    fn is_text(_before: &str, name: &str) -> bool {
        !name
            .strip_prefix(ENVIRONMENT_VALUE)
            .unwrap_or(name)
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ['_', '-', ':'].contains(&c))
    }

    const ESCAPED: bool = true;
}

crate::model::holes::names! {
    /// A value a tool has in a unit (06.150): `environment.<value>`, or one of its `values`.
    ValueHole,
}

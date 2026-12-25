//! What setup actions write in the project's files (spec 05 Formats, `actions`): values in a config file (`set`),
//! lines in a text file (`lines`).

use std::collections::BTreeMap;
use std::fmt;

use forge_core::keypath::{KeyPath, Segments, scalar, text as shown};
use forge_core::template::{Hole, Template, one_of};
use forge_core::toml_doc;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::fields::{OneOrMany, one_or_many};
use crate::ids::RoleName;
use crate::model::values::{DataFormat, Pattern};

/// `set`: values a config file lacks (05.81).
#[derive(Debug, Clone)]
pub struct SetValues {
    /// The file, relative to the unit.
    pub file: String,
    /// Its format, by its name (the `config-formats` data, 03.59).
    pub format: DataFormat,
    /// Each value and where it goes, as written.
    pub values: Vec<(ValuePath, Value)>,
}

impl SetValues {
    /// Each key it writes, by its whole path, with its value as text (`{setup}`, 04.54): a table, and each key it
    /// holds.
    pub fn texts(&self) -> BTreeMap<Segments, String> {
        fn add(out: &mut BTreeMap<Segments, String>, key: Segments, value: &Value) {
            for (k, v) in value.as_object().into_iter().flatten() {
                add(out, key.child(k), v);
            }
            out.insert(key, shown(value));
        }
        let mut out = BTreeMap::new();
        for (at, value) in &self.values {
            let path = match at {
                ValuePath::Key(key) => key.clone(),
                ValuePath::Each { list, key } => Segments::new([list.as_str(), "*", key]),
            };
            add(&mut out, path, value);
        }
        out
    }
}

/// Where `set` puts a value (05.110).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuePath {
    /// `tool.uv.exclude-newer`: one key.
    Key(Segments),
    /// `updates.*.cooldown`: the key in each item of a top-level list of a YAML file (05.92).
    Each {
        /// The list.
        list: String,
        /// The key of its items.
        key: String,
    },
}

impl ValuePath {
    /// The path `text` in a file of `format`; the error says what a path in such a file is.
    pub(crate) fn parse(text: &str, format: DataFormat) -> Result<ValuePath, String> {
        let path = KeyPath::parse(text)?;
        let Some(key) = path.literal() else {
            return match (each(&path), format) {
                (Some(at), DataFormat::Yaml) => Ok(at),
                _ => Err(format!(
                    "{text} names more than one key: only `<list>.*.<key>`, a list at the top of a YAML file, does (05.92)"
                )),
            };
        };
        let depth = key.segments().len();
        match format {
            DataFormat::KvLines if depth != 1 => Err(format!(
                "{text}: the file is `key=value` lines, a path in it is one key (quoted when it has a dot)"
            )),
            DataFormat::Ini if depth != 2 => Err(format!("{text}: a path in an INI file is `<section>.<key>`")),
            DataFormat::Text => Err("a text file has no keys: `lines` adds to it".to_owned()),
            _ if depth == 0 => Err("it names no key".to_owned()),
            _ => Ok(ValuePath::Key(key)),
        }
    }

    /// Why a file of `format` cannot hold `value` at it, if it cannot.
    pub(crate) fn refuses(&self, value: &Value, format: DataFormat) -> Option<String> {
        match format {
            DataFormat::Toml if toml_doc::value_of(value).is_none() => Some(format!("{self}: TOML has no null")),
            DataFormat::Ini | DataFormat::KvLines if scalar(value).is_none() => {
                Some(format!("{self}: the file holds texts and numbers, not lists or maps"))
            }
            _ => None,
        }
    }
}

/// `<list>.*.<key>`.
fn each(path: &KeyPath) -> Option<ValuePath> {
    let (list, rest) = path.split_at(1)?;
    let (star, key) = rest.split_at(1)?;
    let one = |p: &KeyPath| match p.literal()?.segments() {
        [name] => Some(name.clone()),
        _ => None,
    };
    (star.to_string() == "*").then_some(ValuePath::Each { list: one(&list)?, key: one(&key)? })
}

impl fmt::Display for ValuePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValuePath::Key(key) => key.fmt(f),
            ValuePath::Each { list, key } => write!(f, "{}.*.{}", Segments::new([list]), Segments::new([key])),
        }
    }
}

/// `lines`: adds the lines a text file lacks (05.93), a `.gitattributes`' or a `.dockerignore`'s.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddLines {
    /// The file, relative to the unit. Several: the first that exists, else the last. With `each`, relative to the
    /// repository, with `{path}` and `{dir}`.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub file: Vec<Template<LinesHole>>,
    /// Once for each file of this role (`"@dockerfile"`): `{path}` is that file, `{dir}` its directory with a `/`
    /// after it, empty at the root.
    #[serde(default, deserialize_with = "role")]
    #[schemars(with = "Option<String>", regex(pattern = "^@"))]
    pub each: Option<RoleName>,
    /// The comment line written before the lines, unless the file has it.
    pub header: Option<String>,
    /// The lines.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub add: Vec<String>,
    /// Regexes: a file whose text one of them matches is left alone.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub unless: Vec<Pattern>,
}

/// `"@<role>"`.
fn role<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<RoleName>, D::Error> {
    let Some(text) = Option::<String>::deserialize(d)? else { return Ok(None) };
    let name = text.strip_prefix('@').ok_or_else(|| format!("{text:?} is no role: write \"@<role>\""));
    name.and_then(|n| RoleName::parse(n).map_err(|e| e.to_string())).map(Some).map_err(serde::de::Error::custom)
}

/// What the file of `lines` holds, with `each` (05.93).
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum LinesHole {
    /// `{path}`: the role file's path.
    Path,
    /// `{dir}`: its directory, a `/` after it.
    Dir,
}

/// What an action's `what` and `failed` hold.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum ActionHole {
    /// `{files}`: the files it changes.
    Files,
}

/// What a setup's `why` holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
pub enum WhyHole {
    /// `{why}`: its actions' `why`, joined.
    Why,
}

impl Hole for LinesHole {
    fn parse(name: &str) -> Result<LinesHole, String> {
        one_of(name)
    }
}

impl Hole for ActionHole {
    fn parse(name: &str) -> Result<ActionHole, String> {
        one_of(name)
    }
}

impl Hole for WhyHole {
    fn parse(name: &str) -> Result<WhyHole, String> {
        one_of(name)
    }
}

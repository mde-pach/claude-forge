//! The field forms that pack files share, each read and described in a schema one way: one value or a list, a marker,
//! a closed list of words. An optional field left empty (`null`) is a field left out.

use std::borrow::Cow;

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use serde_path_to_error::Segment;

use crate::issues::ptr;

/// One value or a list of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany<T> {
    /// One.
    #[schemars(description = "")]
    One(T),
    /// Several.
    #[schemars(description = "")]
    Many(Vec<T>),
}

// A list is the many, anything else the one, each read with its own error (an untagged enum would lose it).
impl<'de, T: DeserializeOwned> Deserialize<'de> for OneOrMany<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<OneOrMany<T>, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::Array(items) => items.into_iter().map(T::deserialize).collect::<Result<_, _>>().map(OneOrMany::Many),
            one => T::deserialize(one).map(OneOrMany::One),
        };
        read.map_err(serde::de::Error::custom)
    }
}

impl<T> OneOrMany<T> {
    pub(crate) fn into_vec(self) -> Vec<T> {
        match self {
            OneOrMany::One(v) => vec![v],
            OneOrMany::Many(v) => v,
        }
    }

    /// Every element.
    pub fn as_slice(&self) -> &[T] {
        match self {
            OneOrMany::One(v) => std::slice::from_ref(v),
            OneOrMany::Many(v) => v,
        }
    }
}

/// A field written as one value or a list, read as the list, empty when it is left out
/// (`#[serde(default, deserialize_with = "one_or_many")]` with `#[schemars(with = "Option<OneOrMany<T>>")]`).
pub(crate) fn one_or_many<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    some_one_or_many(d).map(Option::unwrap_or_default)
}

/// [`one_or_many`] where an empty list says something else than no field.
pub(crate) fn some_one_or_many<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<Option<Vec<T>>, D::Error> {
    Option::<OneOrMany<T>>::deserialize(d).map(|o| o.map(OneOrMany::into_vec))
}

/// A field left out or empty (`null`), read as the default.
pub(crate) fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Option::<T>::deserialize(d).map(Option::unwrap_or_default)
}

/// A field that may only be `true` (a marker: left out means no, 02.68).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct True;

impl<'de> Deserialize<'de> for True {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<True, D::Error> {
        match bool::deserialize(d)? {
            true => Ok(True),
            false => Err(serde::de::Error::custom("only `true` is accepted here; leave the field out instead")),
        }
    }
}

impl JsonSchema for True {
    fn schema_name() -> Cow<'static, str> {
        "True".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let mut map = serde_json::Map::new();
        map.insert("const".into(), Value::Bool(true));
        Schema::from(map)
    }
}

/// A marker read as a `bool` (`#[serde(default, deserialize_with = "marker")]` with
/// `#[schemars(with = "Option<True>")]`).
pub(crate) fn marker<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Option::<True>::deserialize(d).map(|t| t.is_some())
}

/// A unit variant written as a marker (`{deprecated: true}`).
pub(crate) fn marker_unit<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    True::deserialize(d).map(|_| ())
}

/// The schema of an enum of words whose variants are documented: schemars writes one `const` per word, with its
/// doc, where a file holds one of the words (`#[schemars(transform = words)]`).
pub(crate) fn words(schema: &mut Schema) {
    let Some(Value::Array(one_of)) = schema.get("oneOf") else { return };
    let Some(words) = one_of.iter().map(|v| v.get("const").cloned()).collect::<Option<Vec<Value>>>() else { return };
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "string".into());
    map.insert("enum".into(), Value::Array(words));
    if let Some(rest) = schema.as_object() {
        map.extend(rest.iter().filter(|(k, _)| *k != "oneOf").map(|(k, v)| (k.clone(), v.clone())));
    }
    *schema = Schema::from(map);
}

/// The schema of `T`, a file's type. A field's `default` is written when it says something: what a field left out
/// reads as in Rust (`false`, an empty list) may be a value the field does not take (a marker's).
pub(crate) fn schema_of<T: JsonSchema>() -> Value {
    let settings = SchemaSettings::default().with_transform(RecursiveTransform(no_empty_default));
    settings.into_generator().into_root_schema_for::<T>().to_value()
}

fn no_empty_default(schema: &mut Schema) {
    let empty = |v: &Value| match v {
        Value::Null | Value::Bool(false) => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    };
    if schema.get("default").is_some_and(empty) {
        schema.remove("default");
    }
}

/// Why `T` does not read `value`, with the pointer of the field it refuses; `None` when it does. The path ends at an
/// untagged choice, which serde reads without one.
pub fn refusal<T: DeserializeOwned>(value: &Value) -> Option<(String, String)> {
    let e = serde_path_to_error::deserialize::<_, T>(value).err()?;
    let mut at = String::new();
    for segment in e.path() {
        at = match segment {
            Segment::Seq { index } => ptr(&at, index),
            Segment::Map { key } | Segment::Enum { variant: key } => ptr(&at, key),
            Segment::Unknown => break,
        };
    }
    Some((at, e.into_inner().to_string()))
}

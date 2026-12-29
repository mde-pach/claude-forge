//! The field forms that pack files share, each read and described in a schema one way: one value or a list, a marker,
//! a closed list of words. An optional field left empty (`null`) is a field left out.

use std::borrow::Cow;
use std::fmt::Display;
use std::marker::PhantomData;

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use serde_path_to_error::Segment;

use crate::issues::ptr;
use forge_core::pattern::Pattern;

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
            Value::Array(items) => {
                let each = items.iter().enumerate().map(|(i, item)| part(item, &ptr("", i)));
                each.collect::<Result<_, _>>().map(OneOrMany::Many)
            }
            one => part(&one, "").map(OneOrMany::One),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// Reads an enum whose forms are told apart by how each is written, the first that fits, with the error of that one alone (an
/// untagged enum would lose it).
macro_rules! told_apart {
    ($of:ident { $($is:expr => $form:path),+; $other:path }) => {
        impl<'de> serde::Deserialize<'de> for $of {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<$of, D::Error> {
                let written = serde_json::Value::deserialize(d)?;
                $(
                    let is: fn(&serde_json::Value) -> bool = $is;
                    if is(&written) {
                        return $crate::fields::part(&written, "").map($form).map_err(serde::de::Error::custom);
                    }
                )+
                $crate::fields::part(&written, "").map($other).map_err(serde::de::Error::custom)
            }
        }
    };
}
pub(crate) use told_apart;

/// What opens and closes the pointer an error starts with ([`refused_at`]): no pack's text holds it.
const AT: char = '\u{1}';

/// The error of a value serde reads without its place, refused at `at`, a pointer inside it: [`refusal`] adds it to the
/// value's own.
pub(crate) fn refused_at(at: &str, why: impl Display) -> String {
    format!("{AT}{at}{AT}{why}")
}

/// `value`, a part of what serde reads at once, at `at` in it.
pub(crate) fn part<T: DeserializeOwned>(value: &Value, at: &str) -> Result<T, String> {
    T::deserialize(value).map_err(|e| {
        let (inner, why) = refusal::<T>(value).unwrap_or_else(|| (String::new(), e.to_string()));
        refused_at(&format!("{at}{inner}"), why)
    })
}

/// A struct whose fields stand beside its holder's (`#[serde(flatten, deserialize_with = "flat")]` with
/// `#[schemars(with = "Flat<T>")]`): serde reads one without saying which of its fields it refuses.
pub(crate) fn flat<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<T, D::Error> {
    let fields = serde_json::Map::<String, Value>::deserialize(d)?;
    part(&Value::Object(fields), "").map_err(serde::de::Error::custom)
}

/// The schema of a struct read by [`flat`]: its holder refers to its fields, which a schema has once.
pub(crate) struct Flat<T>(PhantomData<T>);

impl<T: JsonSchema> JsonSchema for Flat<T> {
    fn schema_name() -> Cow<'static, str> {
        Fields::<T>::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({"allOf": [generator.subschema_for::<Fields<T>>()]})
    }
}

/// The fields of `T`, others allowed beside them.
struct Fields<T>(PhantomData<T>);

/// What the name of a [`Fields`] ends with, after that of its type.
const FIELDS: &str = "_fields";

impl<T: JsonSchema> JsonSchema for Fields<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("{}{FIELDS}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut fields = T::json_schema(generator);
        fields.remove("additionalProperties");
        fields.remove("unevaluatedProperties");
        fields
    }
}

impl<T> OneOrMany<T> {
    pub(crate) fn into_vec(self) -> Vec<T> {
        match self {
            OneOrMany::One(v) => vec![v],
            OneOrMany::Many(v) => v,
        }
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            OneOrMany::One(v) => std::slice::from_mut(v),
            OneOrMany::Many(v) => v,
        }
    }

    /// Every element, with where it is written, the whole being at `at`.
    pub(crate) fn placed(&self, at: impl Into<String>) -> impl Iterator<Item = (String, &T)> {
        let (one, at) = (matches!(self, OneOrMany::One(_)), at.into());
        let place = move |i| if one { at.clone() } else { ptr(&at, i) };
        self.as_slice().iter().enumerate().map(move |(i, value)| (place(i), value))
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

/// The key path `text` writes, and whether `+` at its end says it is of a list added to (`lint.extend-select+`).
pub(crate) fn adding(text: &str) -> (&str, bool) {
    let text = text.trim();
    text.strip_suffix('+').map_or((text, false), |path| (path, true))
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

/// `true`, or what more there is to say.
#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of what `true_or` reads")]
pub(crate) enum TrueOr<T> {
    /// Nothing more.
    True(True),
    /// More.
    More(T),
}

/// A field that is `true`, read as the default, or says more (`#[schemars(with = "Option<TrueOr<T>>")]`).
pub(crate) fn true_or<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<Option<T>, D::Error> {
    let read = match Value::deserialize(d)? {
        Value::Null => return Ok(None),
        word @ Value::Bool(_) => part::<True>(&word, "").map(|True| T::default()),
        more => part(&more, ""),
    };
    read.map(Some).map_err(serde::de::Error::custom)
}

/// A unit variant written as a marker (`{deprecated: true}`).
pub(crate) fn marker_unit<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    True::deserialize(d).map(|_| ())
}

/// An expression read on a whole text ([`Pattern::of_text`]).
pub(crate) fn of_text<'de, D: Deserializer<'de>>(d: D) -> Result<Pattern, D::Error> {
    Pattern::of_text(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

#[derive(Deserialize)]
struct Text(#[serde(deserialize_with = "of_text")] Pattern);

/// [`of_text`] where the field may be left out.
pub(crate) fn some_of_text<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Pattern>, D::Error> {
    Option::<Text>::deserialize(d).map(|o| o.map(|Text(p)| p))
}

/// [`of_text`] where one or a list is written, empty when the field is left out.
pub(crate) fn many_of_text<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Pattern>, D::Error> {
    one_or_many::<_, Text>(d).map(|all| all.into_iter().map(|Text(p)| p).collect())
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
    let mut schema = settings.into_generator().into_root_schema_for::<T>().to_value();
    // a type that also stands on its own is its fields and no other
    if let Some(Value::Object(types)) = schema.get_mut("$defs") {
        let shared: Vec<String> =
            types.keys().filter_map(|name| name.strip_suffix(FIELDS)).map(str::to_owned).collect();
        for name in shared {
            let closed = json!({"$ref": format!("#/$defs/{name}{FIELDS}"), "unevaluatedProperties": false});
            types.entry(name).and_modify(|own| *own = closed);
        }
    }
    schema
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
    let why = e.into_inner().to_string();
    // the place inside a part, which the part's error starts with
    match why.strip_prefix(AT).and_then(|rest| rest.split_once(AT)) {
        Some((inner, why)) => Some((format!("{at}{inner}"), why.to_owned())),
        None => Some((at, why)),
    }
}

/// Every value `T` refuses in `value`, each with its place: what is refused is taken out, and the rest read again.
pub(crate) fn refusals<T: DeserializeOwned>(value: &Value) -> Vec<(String, String)> {
    let mut rest = value.clone();
    let mut out = Vec::new();
    // the places taken out, as `rest` had them: a list's later items moved up by one
    let mut taken: Vec<String> = Vec::new();
    while let Some((at, why)) = refusal::<T>(&rest) {
        // refused for what is not there any more: it is no other mistake
        let emptied = taken.iter().any(|t| t.rsplit_once('/').is_some_and(|(holder, _)| holder == at));
        if !emptied {
            out.push((taken.iter().rev().fold(at.clone(), |at, gone| before(&at, gone)), why));
        }
        if !take(&mut rest, &at) {
            break;
        }
        taken.push(at);
    }
    out
}

/// Where the value at `at` was before the one at `gone` was taken out.
fn before(at: &str, gone: &str) -> String {
    let moved = || {
        let (holder, index) = gone.rsplit_once('/')?;
        let gone: usize = index.parse().ok()?;
        let inside = at.strip_prefix(holder)?.strip_prefix('/')?;
        let (index, below) = inside.split_at(inside.find('/').unwrap_or(inside.len()));
        let index: usize = index.parse().ok()?;
        Some(format!("{holder}/{}{below}", if index >= gone { index + 1 } else { index }))
    };
    moved().unwrap_or_else(|| at.to_owned())
}

/// Takes the value at `at` out of `value`; whether there was one.
fn take(value: &mut Value, at: &str) -> bool {
    let Some((holder, name)) = at.rsplit_once('/') else { return false };
    match value.pointer_mut(holder) {
        Some(Value::Object(fields)) => fields.shift_remove(&name.replace("~1", "/").replace("~0", "~")).is_some(),
        Some(Value::Array(items)) => {
            name.parse().ok().filter(|i| *i < items.len()).map(|i: usize| items.remove(i)).is_some()
        }
        _ => false,
    }
}

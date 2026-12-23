//! JSON whose strings are templates (a server's settings, a served operation's output, a test project's manifest):
//! parsed once over the vocabulary of its place, filled with values that are JSON themselves.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use crate::template::{Hole, Template, TemplateError};

/// A JSON value whose strings are templates of the vocabulary `H`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonTemplate<H> {
    /// A string.
    Text(Template<H>),
    /// A list.
    List(Vec<JsonTemplate<H>>),
    /// An object, its keys in order.
    Map(Vec<(String, JsonTemplate<H>)>),
    /// A number, a boolean or `null`.
    Value(Value),
}

/// What stands for a placeholder of a [`JsonTemplate`].
#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    /// A value: in place of a string that is only the placeholder, as text inside a longer one.
    Value(Value),
    /// Items: in a list, each an item in place of a string that is only the placeholder; elsewhere their texts, joined by
    /// a space. Without an item, the string is left out, with the key or the list item it is.
    Each(Vec<Value>),
}

impl Given {
    /// Its text inside a string; `None` for no item.
    fn text(&self) -> Option<String> {
        let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
        match self {
            Given::Value(v) => Some(text(v)),
            Given::Each(items) if items.is_empty() => None,
            Given::Each(items) => Some(items.iter().map(text).collect::<Vec<_>>().join(" ")),
        }
    }
}

impl<H: Hole> JsonTemplate<H> {
    /// Reads `v`; a `{name}` in one of its strings that `H` does not define is an error.
    #[expect(clippy::disallowed_methods, reason = "the wire form of a template")]
    pub fn parse(v: Value) -> Result<JsonTemplate<H>, TemplateError> {
        Ok(match v {
            Value::String(s) => JsonTemplate::Text(Template::parse(&s)?),
            Value::Array(items) => {
                JsonTemplate::List(items.into_iter().map(JsonTemplate::parse).collect::<Result<_, _>>()?)
            }
            Value::Object(map) => JsonTemplate::Map(
                map.into_iter().map(|(k, v)| Ok((k, JsonTemplate::parse(v)?))).collect::<Result<_, _>>()?,
            ),
            other => JsonTemplate::Value(other),
        })
    }
}

impl<H> JsonTemplate<H> {
    /// The JSON with each placeholder's value in its place; `None` when it is a string left out ([`Given::Each`]).
    pub fn fill(&self, value: &dyn Fn(&H) -> Given) -> Option<Value> {
        match self {
            JsonTemplate::Text(t) => match t.lone().map(value) {
                Some(Given::Value(v)) => Some(v),
                Some(items) => items.text().map(Value::String),
                None => t.try_fill(|h| value(h).text().map(Into::into).ok_or(())).ok().map(Value::String),
            },
            JsonTemplate::List(items) => Some(Value::Array(items.iter().flat_map(|i| i.items(value)).collect())),
            JsonTemplate::Map(map) => Some(Value::Object(
                map.iter().filter_map(|(k, v)| Some((k.clone(), v.fill(value)?))).collect::<Map<_, _>>(),
            )),
            JsonTemplate::Value(v) => Some(v.clone()),
        }
    }

    /// What it gives as an item of a list.
    fn items(&self, value: &dyn Fn(&H) -> Given) -> Vec<Value> {
        if let JsonTemplate::Text(t) = self
            && let Some(Given::Each(items)) = t.lone().map(value)
        {
            return items;
        }
        self.fill(value).into_iter().collect()
    }

    /// Its placeholders, in order, each as often as it is written.
    pub fn holes(&self) -> Vec<&H> {
        match self {
            JsonTemplate::Text(t) => t.holes().collect(),
            JsonTemplate::List(items) => items.iter().flat_map(JsonTemplate::holes).collect(),
            JsonTemplate::Map(map) => map.iter().flat_map(|(_, v)| v.holes()).collect(),
            JsonTemplate::Value(_) => Vec::new(),
        }
    }
}

/// Pack data writes it as JSON, parsed as it is read.
impl<'de, H: Hole> Deserialize<'de> for JsonTemplate<H> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<JsonTemplate<H>, D::Error> {
        JsonTemplate::parse(Value::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl<H> JsonSchema for JsonTemplate<H> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        Value::schema_name()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        Value::json_schema(g)
    }
}

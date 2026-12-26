//! What a tool file says release by release (spec 06 "Versions"): the releases it covers (`releases`), any section that
//! changes from a release on ([`ByRelease`]), and the codes and their names (`codes`, `renamed`). The same types are the
//! file's schema and the model.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use forge_core::version::Version;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::fields::part;

/// `{<release>: value}`: each value holds from its release to the next one written, `null`: there is none from there.
/// A value written alone holds for every release (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByRelease<T>(BTreeMap<Option<Version>, Option<T>>);

impl<T> Default for ByRelease<T> {
    fn default() -> ByRelease<T> {
        ByRelease(BTreeMap::new())
    }
}

impl<T> ByRelease<T> {
    /// What holds at `release`.
    pub fn at(&self, release: &Version) -> Option<&T> {
        self.0.range(..=Some(release.clone())).next_back()?.1.as_ref()
    }

    /// Each release something changes at, oldest first, with what holds from there.
    pub fn changes(&self) -> impl DoubleEndedIterator<Item = (Option<&Version>, Option<&T>)> {
        self.0.iter().map(|(from, value)| (from.as_ref(), value.as_ref()))
    }

    /// Every value, the oldest release's first.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.0.values().flatten()
    }

    /// Each value as `f` makes it, given the release it holds from.
    pub(crate) fn map<U>(self, mut f: impl FnMut(Option<&Version>, T) -> U) -> ByRelease<U> {
        let made = self.0.into_iter().map(|(from, value)| {
            let value = value.map(|v| f(from.as_ref(), v));
            (from, value)
        });
        ByRelease(made.collect())
    }
}

/// Whether `value` is written release by release: a map whose keys start with a number.
fn by_release(value: &Value) -> bool {
    value.as_object().and_then(|m| m.keys().next()).is_some_and(|k| k.starts_with(|c: char| c.is_ascii_digit()))
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for ByRelease<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ByRelease<T>, D::Error> {
        let value = Value::deserialize(d)?;
        let read = match by_release(&value) {
            true => part::<BTreeMap<Version, Option<T>>>(&value, "")
                .map(|each| each.into_iter().map(|(from, value)| (Some(from), value)).collect()),
            false => part(&value, "").map(|alone| BTreeMap::from([(None, Some(alone))])),
        };
        read.map(ByRelease).map_err(serde::de::Error::custom)
    }
}

impl<T: JsonSchema> JsonSchema for ByRelease<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("{}ByRelease", T::schema_name()).into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let one = generator.subschema_for::<T>();
        let each = generator.subschema_for::<Option<T>>();
        json_schema!({
            "if": {"type": "object", "minProperties": 1, "propertyNames": {"pattern": "^[0-9]"}},
            "then": {"additionalProperties": each},
            "else": one,
        })
    }
}

/// What a version of the tool that its file does not cover counts as (06.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub(crate) enum NotCovered {
    /// Another program of that name: the tool is not there.
    Absent,
}

/// The releases a tool file covers (`releases`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Releases {
    /// The oldest release Forge drives.
    #[schemars(with = "String")]
    pub covers: Version,
    /// The first release past them, which Forge does not drive; absent: every later one is covered.
    #[schemars(with = "Option<String>")]
    pub until: Option<Version>,
    /// What a version it does not cover counts as; without it, the tool is there and Forge does not drive it.
    pub(crate) not_covered: Option<NotCovered>,
    /// The newest release the file was proven on.
    #[schemars(with = "String")]
    pub(crate) tested: Version,
    /// The changelog or release notes for each release something changes at.
    #[schemars(with = "BTreeMap<String, String>")]
    #[schemars(extend("minProperties" = 1))]
    pub(crate) sources: BTreeMap<Version, String>,
    /// The move from a release to the newest of `sources`, which Forge prefers (05.107).
    #[serde(default)]
    pub(crate) migration: ByRelease<Guide>,
}

/// The releases a tool file covers, as Forge says them: `1.0.0 and later`, `1.0.0 to before 2.0.0`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    from: Version,
    until: Option<Version>,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.until {
            Some(until) => write!(f, "{} to before {until}", self.from),
            None => write!(f, "{} and later", self.from),
        }
    }
}

impl Releases {
    /// Its span (06.158).
    pub fn span(&self) -> Span {
        Span { from: self.covers.clone(), until: self.until.clone() }
    }

    /// Whether Forge drives `release`.
    pub(crate) fn cover(&self, release: &Version) -> bool {
        *release >= self.covers && self.until.as_ref().is_none_or(|end| release < end)
    }

    /// Each move to the newest release something changed at: the releases it starts from (`None`: the ones before those
    /// the file covers), the first one past them, and the guide.
    pub(crate) fn moves(&self) -> impl Iterator<Item = (Option<&Version>, &Version, &Guide)> {
        let ends = self.migration.changes().filter_map(|(from, _)| from).skip(1).chain(self.sources.keys().next_back());
        let moves = self.migration.changes().zip(ends);
        moves.filter_map(|((from, guide), to)| Some((from.filter(|f| **f >= self.covers), to, guide?)))
    }
}

/// What the agent needs to move a project to what Forge prefers (05.107): written from the official migration
/// documentation, which `sources` names.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    /// The move, step by step: what changes, how the old settings map to the new, what has no equivalent.
    #[schemars(length(min = 1))]
    pub(crate) guide: String,
    /// The official documentation it is written from (URLs).
    #[schemars(length(min = 1))]
    pub(crate) sources: Vec<String>,
}

/// A tool's diagnostic codes, by release.
#[derive(Debug, Clone, Default)]
pub struct Codes {
    /// The codes each release added, under their name of today (`codes`).
    pub(crate) added: BTreeMap<Version, Vec<String>>,
    /// What each release renamed, from the old name to the new (`renamed`).
    pub(crate) renamed: BTreeMap<Version, BTreeMap<String, String>>,
}

impl Codes {
    /// The first release that has `code`; `None`: the file does not say, so every one has it.
    pub fn since(&self, code: &str) -> Option<&Version> {
        self.added.iter().find(|(_, codes)| codes.iter().any(|c| c == code)).map(|(since, _)| since)
    }

    /// The renames later than `release`, oldest first.
    fn after(&self, release: &Version) -> impl DoubleEndedIterator<Item = &BTreeMap<String, String>> {
        self.renamed.iter().filter(move |(since, _)| *since > release).map(|(_, names)| names)
    }

    /// The name `release` uses for `code`.
    pub fn name_on<'a>(&'a self, code: &'a str, release: &Version) -> &'a str {
        self.after(release)
            .rev()
            .fold(code, |code, names| names.iter().find(|(_, new)| *new == code).map_or(code, |(old, _)| old.as_str()))
    }

    /// The name of today for the code `release` reports as `reported`.
    pub fn canonical<'a>(&'a self, reported: &'a str, release: &Version) -> &'a str {
        self.after(release).fold(reported, |code, names| names.get(code).map_or(code, String::as_str))
    }
}

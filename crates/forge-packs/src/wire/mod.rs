//! The wire types: one serde + schemars type per file kind, exactly the YAML of the spec's Formats, every struct
//! closed (`deny_unknown_fields`). Private to the crate: the loader turns them into the domain types of
//! [`crate::model`] once, and nothing downstream sees them (ARCHITECTURE.md design rule 1).
//!
//! The JSON Schemas of [`crate::schemas`] are generated from these types, and the loader validates each file
//! against the same schema before deserialising it, so a schema and the loader never disagree (02.50).

pub(crate) mod capability;
pub(crate) mod catalogue;
pub(crate) mod condition;
pub(crate) mod ecosystem;
pub(crate) mod pack;
pub(crate) mod policy;
pub(crate) mod project;
pub(crate) mod role;
pub(crate) mod rule;
pub(crate) mod setup;
pub(crate) mod tool;

use std::borrow::Cow;
use std::collections::HashMap;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use jsonschema::JsonType;
use jsonschema::error::{TypeKind, ValidationError, ValidationErrorKind};
use rayon::prelude::*;
use serde_path_to_error::Segment;

use crate::issues::{FileRef, Issues};
use crate::source::TreeFile;

/// One value or a list of them.
#[derive(Debug, Clone, JsonSchema)]
#[serde(untagged)]
pub(crate) enum OneOrMany<T> {
    One(T),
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
}

/// A field written as one value or a list, read as the list (`#[serde(default, deserialize_with = "one_or_many")]`
/// with `#[schemars(with = "Option<OneOrMany<T>>")]`).
pub(crate) fn one_or_many<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    OneOrMany::deserialize(d).map(OneOrMany::into_vec)
}

/// A marker field read as a `bool`: only `true` is accepted, absent is `false` (`#[serde(default, deserialize_with =
/// "marker")]` with `#[schemars(with = "Option<True>")]`).
pub(crate) fn marker<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    True::deserialize(d).map(|_| true)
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

/// A field that may only be `true` (a marker: absent means no).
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

/// The file kinds with a schema (spec 02 Layout, 07 Formats), by the schema's file name stem
/// (`schemas/<name>.schema.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::IntoStaticStr, strum::VariantArray)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum Kind {
    Pack,
    Ecosystem,
    Rule,
    Policy,
    Capability,
    Catalogue,
    Role,
    Tool,
    Command,
    Setup,
    #[strum(serialize = "forge")]
    Project,
    Personal,
}

impl Kind {
    pub(crate) fn schema(self) -> Value {
        fn of<T: JsonSchema>() -> Value {
            schemars::schema_for!(T).to_value()
        }
        match self {
            Kind::Pack => of::<pack::PackFile>(),
            Kind::Ecosystem => of::<ecosystem::EcosystemFile>(),
            Kind::Rule => of::<rule::RuleFile>(),
            Kind::Policy => of::<policy::PolicyFile>(),
            Kind::Capability => of::<capability::CapabilityFile>(),
            Kind::Catalogue => of::<catalogue::CatalogueFile>(),
            Kind::Role => of::<role::RoleFile>(),
            Kind::Tool => of::<tool::ToolFile>(),
            Kind::Command => of::<crate::model::command::Command>(),
            Kind::Setup => of::<setup::SetupFile>(),
            Kind::Project => of::<project::ProjectFile>(),
            Kind::Personal => of::<project::PersonalFile>(),
        }
    }
}

/// Every schema error of `value`, as `(pointer, message)`.
/// - An undefined field is one error per field, at the field itself (02.49): jsonschema reports it at the object
///   holding it.
/// - A failed choice (`anyOf`/`oneOf`: an untagged or tagged enum) says nothing of why each branch failed: it is
///   replaced by the deepest errors of its branches, which name the field actually wrong.
/// - An optional field's schema allows `null` too: "is not of type null" beside another error at the same place
///   says nothing, and is dropped.
pub(crate) fn schema_errors(validator: &jsonschema::Validator, value: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in validator.iter_errors(value) {
        let at = e.instance_path().as_str();
        let (ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context }) = e.kind() else {
            leaves(&e, &mut out);
            continue;
        };
        let mut inside = Vec::new();
        context.iter().flatten().for_each(|e| leaves(e, &mut inside));
        inside.retain(|e| !e.null);
        let depth = |p: &str| p.matches('/').count();
        let deepest = inside.iter().map(|e| depth(&e.at)).max().unwrap_or(0);
        if deepest <= depth(at) {
            out.push(Leaf { at: at.to_owned(), message: "matches none of the accepted forms".into(), null: false });
        } else {
            out.extend(inside.into_iter().filter(|e| depth(&e.at) == deepest));
        }
    }
    let alone = |at: &str| out.iter().filter(|e| e.at == at).count() == 1;
    out.iter().filter(|e| !e.null || alone(&e.at)).map(|e| (e.at.clone(), e.message.clone())).collect()
}

/// One schema error to report.
struct Leaf {
    at: String,
    message: String,
    /// It only says the value is not `null`.
    null: bool,
}

/// An error as the leaves to report: a choice's by its branches' leaves, an undefined field's per field.
fn leaves(e: &ValidationError<'_>, out: &mut Vec<Leaf>) {
    let at = e.instance_path().as_str();
    match e.kind() {
        ValidationErrorKind::AdditionalProperties { unexpected } => out.extend(unexpected.iter().map(|key| Leaf {
            at: crate::issues::ptr(at, key),
            message: undefined_field(key),
            null: false,
        })),
        ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
            context.iter().flatten().for_each(|e| leaves(e, out));
        }
        kind => {
            let null = matches!(kind, ValidationErrorKind::Type { kind: TypeKind::Single(JsonType::Null) });
            out.push(Leaf { at: at.to_owned(), message: e.to_string(), null });
        }
    }
}

/// The message of an undefined field (02.49).
pub(crate) fn undefined_field(key: &str) -> String {
    format!("{key} is not a field of this file kind (02.49)")
}

/// Reads files of every kind: strict YAML, then the kind's schema (every violation, with its pointer), then serde.
/// Each kind's validator is compiled once per reader. The files to read can be parsed beforehand, all at once
/// ([`Reader::prepare`]); a file read then takes its parsed value.
#[derive(Default)]
pub(crate) struct Reader {
    validators: HashMap<Kind, Option<jsonschema::Validator>>,
    /// Files parsed beforehand.
    parsed: HashMap<FileRef, Result<Value, Vec<String>>>,
    /// Whether bundled files skip the checks that only find load issues ([`crate::BundledChecks::Trusted`]).
    trust_bundled: bool,
}

/// Strict YAML (02.48) as JSON, or why the text is refused (one message per problem).
fn parse(bytes: &[u8]) -> Result<Value, Vec<String>> {
    let text = std::str::from_utf8(bytes).map_err(|_| vec!["the file is not UTF-8".to_owned()])?;
    forge_core::yaml::parse_strict(text).map_err(|e| e.problems.iter().map(ToString::to_string).collect())
}

impl Reader {
    /// A reader; `trust_bundled`: bundled files skip the schema check.
    pub(crate) fn new(trust_bundled: bool) -> Reader {
        Reader { trust_bundled, ..Reader::default() }
    }

    /// Whether bundled files skip the checks that only find load issues.
    pub(crate) fn trusts_bundled(&self) -> bool {
        self.trust_bundled
    }

    /// Strict YAML (02.48) as JSON; a refused text is one issue per problem.
    pub(crate) fn yaml(file: &FileRef, bytes: &[u8], issues: &mut Issues) -> Option<Value> {
        Reader::reported(file, parse(bytes), issues)
    }

    fn reported(file: &FileRef, parsed: Result<Value, Vec<String>>, issues: &mut Issues) -> Option<Value> {
        match parsed {
            Ok(value) => Some(value),
            Err(problems) => {
                for problem in problems {
                    issues.error(file, "", problem);
                }
                None
            }
        }
    }

    /// Parses `files` (each YAML file, with its JSON when the build made it) on every core, for the reads that
    /// follow.
    pub(crate) fn prepare(&mut self, files: Vec<&TreeFile>) {
        self.parsed.par_extend(files.into_par_iter().map(|f| {
            let parsed = match f.json.map(serde_json::from_slice) {
                Some(Ok(value)) => Ok(value),
                _ => parse(f.content.as_bytes()),
            };
            (f.file.clone(), parsed)
        }));
    }

    /// [`Reader::yaml`], taking the value parsed beforehand when there is one.
    pub(crate) fn yaml_of(&mut self, file: &FileRef, bytes: &[u8], issues: &mut Issues) -> Option<Value> {
        let parsed = match self.parsed.remove(file) {
            Some(parsed) => parsed,
            None => parse(bytes),
        };
        Reader::reported(file, parsed, issues)
    }

    /// The file as `T`, the wire type of `kind`.
    pub(crate) fn read<T: DeserializeOwned>(
        &mut self,
        kind: Kind,
        file: &FileRef,
        bytes: &[u8],
        issues: &mut Issues,
    ) -> Option<T> {
        let value = self.yaml_of(file, bytes, issues)?;
        self.value(kind, file, value, issues)
    }

    /// The file as `T` with its JSON, for the sections the domain keeps as validated JSON.
    pub(crate) fn read_raw<T: DeserializeOwned>(
        &mut self,
        kind: Kind,
        file: &FileRef,
        bytes: &[u8],
        issues: &mut Issues,
    ) -> Option<(T, Value)> {
        let value = self.yaml_of(file, bytes, issues)?;
        let t = self.value(kind, file, value.clone(), issues)?;
        Some((t, value))
    }

    /// A parsed value as `T`, the wire type of `kind`.
    pub(crate) fn value<T: DeserializeOwned>(
        &mut self,
        kind: Kind,
        file: &FileRef,
        value: Value,
        issues: &mut Issues,
    ) -> Option<T> {
        let trusted = self.trust_bundled && file.origin() == crate::issues::Origin::Bundled;
        let validator = if trusted {
            None
        } else {
            self.validators.entry(kind).or_insert_with(|| jsonschema::validator_for(&kind.schema()).ok()).as_ref()
        };
        if let Some(validator) = validator {
            let errors = schema_errors(validator, &value);
            if !errors.is_empty() {
                for (at, message) in errors {
                    issues.error(file, at, message);
                }
                return None;
            }
        }
        match T::deserialize(&value) {
            Ok(v) => Some(v),
            Err(e) => {
                issues.error(file, field_refused::<T>(&value), e.to_string());
                None
            }
        }
    }
}

/// The pointer of the field `T` refuses in `value`: read again with its path followed, which only a refusal pays.
/// The path ends at an untagged choice, which serde reads without one.
fn field_refused<T: DeserializeOwned>(value: &Value) -> String {
    let Err(e) = serde_path_to_error::deserialize::<_, T>(value) else { return String::new() };
    let mut at = String::new();
    for segment in e.path() {
        at = match segment {
            Segment::Seq { index } => crate::issues::ptr(&at, index),
            Segment::Map { key } | Segment::Enum { variant: key } => crate::issues::ptr(&at, key),
            Segment::Unknown => return at,
        };
    }
    at
}

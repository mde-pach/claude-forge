//! The wire types: one serde + schemars type per file kind, exactly the YAML of the spec's Formats, every struct
//! closed (`deny_unknown_fields`). Private to the crate: the loader turns them into the domain types of
//! [`crate::model`] once, and nothing downstream sees them (PLAN §6 rule 1).
//!
//! The JSON Schemas of [`crate::schemas`] are generated from these types, and the loader validates each file
//! against the same schema before deserialising it, so a schema and the loader never disagree (02.50).

pub(crate) mod capability;
pub(crate) mod command;
pub(crate) mod condition;
pub(crate) mod data;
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

use crate::issues::{FileRef, Issues};

/// One value or a list of them.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum OneOrMany<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> OneOrMany<T> {
    pub(crate) fn into_vec(self) -> Vec<T> {
        match self {
            OneOrMany::One(v) => vec![v],
            OneOrMany::Many(v) => v,
        }
    }
}

/// A field that may only be `true` (a marker: absent means no).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct True;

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

/// The file kinds with a schema (spec 02 Layout, 07 Formats).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Pack,
    Ecosystem,
    Rule,
    Policy,
    Capability,
    Role,
    Tool,
    Command,
    Setup,
    Project,
    Personal,
}

impl Kind {
    pub(crate) const ALL: [Kind; 11] = [
        Kind::Pack,
        Kind::Ecosystem,
        Kind::Rule,
        Kind::Policy,
        Kind::Capability,
        Kind::Role,
        Kind::Tool,
        Kind::Command,
        Kind::Setup,
        Kind::Project,
        Kind::Personal,
    ];

    /// The schema's file name stem (`schemas/<name>.schema.json`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Pack => "pack",
            Kind::Ecosystem => "ecosystem",
            Kind::Rule => "rule",
            Kind::Policy => "policy",
            Kind::Capability => "capability",
            Kind::Role => "role",
            Kind::Tool => "tool",
            Kind::Command => "command",
            Kind::Setup => "setup",
            Kind::Project => "forge",
            Kind::Personal => "personal",
        }
    }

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
            Kind::Role => of::<role::RoleFile>(),
            Kind::Tool => of::<tool::ToolFile>(),
            Kind::Command => of::<command::CommandFile>(),
            Kind::Setup => of::<setup::SetupFile>(),
            Kind::Project => of::<project::ProjectFile>(),
            Kind::Personal => of::<project::PersonalFile>(),
        }
    }
}

/// Every schema error of `value`, as `(pointer, message)`. An undefined field is one error per field, at the
/// field itself (02.49): jsonschema reports it at the object holding it.
pub(crate) fn schema_errors(validator: &jsonschema::Validator, value: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in validator.iter_errors(value) {
        let at = e.instance_path().as_str().to_owned();
        match e.kind() {
            jsonschema::error::ValidationErrorKind::AdditionalProperties { unexpected } => {
                out.extend(unexpected.iter().map(|key| (crate::issues::ptr(&at, key), undefined_field(key))));
            }
            _ => out.push((at, e.to_string())),
        }
    }
    out
}

/// The message of an undefined field (02.49).
pub(crate) fn undefined_field(key: &str) -> String {
    format!("{key} is not a field of this file kind (02.49)")
}

/// Reports schema errors. An error of `anyOf`/`oneOf` (an untagged or tagged choice) says nothing of why each
/// branch failed: it is replaced by the deepest errors found inside it, which name the field actually wrong.
fn report(
    validator: &jsonschema::Validator,
    value: &Value,
    errors: Vec<(String, String)>,
    file: &FileRef,
    issues: &mut Issues,
) {
    let is_choice = |m: &str| {
        m.contains("not valid under any of the schemas listed in the 'anyOf'") || m.contains("listed in the 'oneOf'")
    };
    let leaves: Vec<(String, String)> = if errors.iter().any(|(_, m)| is_choice(m)) {
        let evaluation = validator.evaluate(value);
        evaluation
            .iter_errors()
            .flat_map(|e| {
                let at = e.instance_location.as_str();
                match e.error.keyword() {
                    // The evaluation API keeps only the message: the unexpected keys are its quoted names.
                    "additionalProperties" => e
                        .error
                        .message()
                        .split('\'')
                        .skip(1)
                        .step_by(2)
                        .map(|key| (crate::issues::ptr(at, key), undefined_field(key)))
                        .collect(),
                    _ => vec![(at.to_owned(), e.error.to_string())],
                }
            })
            .filter(|(_, m)| !is_choice(m) && !m.ends_with("is not of type \"null\""))
            .collect()
    } else {
        Vec::new()
    };
    // An optional field's schema allows `null` too; "is not of type null" beside the real error says nothing.
    let errors: Vec<(String, String)> = errors
        .iter()
        .filter(|(p, m)| !(m.ends_with("is not of type \"null\"") && errors.iter().filter(|(q, _)| q == p).count() > 1))
        .cloned()
        .collect();
    let depth = |p: &str| p.matches('/').count();
    let within = |p: &str, base: &str| p == base || p.starts_with(base) && p.as_bytes().get(base.len()) == Some(&b'/');
    for (path, message) in errors {
        if !is_choice(&message) {
            issues.error(file, path, message);
            continue;
        }
        let inside: Vec<&(String, String)> = leaves.iter().filter(|(p, _)| within(p, &path)).collect();
        let deepest = inside.iter().map(|(p, _)| depth(p)).max().unwrap_or(0);
        if inside.is_empty() || deepest <= depth(&path) {
            issues.error(file, path, "matches none of the accepted forms");
            continue;
        }
        for (p, m) in inside.into_iter().filter(|(p, _)| depth(p) == deepest) {
            issues.error(file, p.clone(), m.clone());
        }
    }
}

/// Reads files of every kind: strict YAML, then the kind's schema (every violation, with its pointer), then serde.
/// Each kind's validator is compiled once per reader. The files to read can be parsed beforehand, all at once
/// ([`Reader::prepare`]); a file read then takes its parsed value.
#[derive(Default)]
pub(crate) struct Reader {
    validators: HashMap<Kind, Option<jsonschema::Validator>>,
    /// Files parsed beforehand, by their bytes' address and length.
    parsed: HashMap<(usize, usize), Result<Value, Vec<String>>>,
    /// Whether bundled files skip the schema check ([`crate::BundledChecks::Trusted`]).
    pub(crate) trust_bundled: bool,
}

/// A text's key in [`Reader`]'s parsed files: where its bytes are, and how many.
fn key(bytes: &[u8]) -> (usize, usize) {
    (bytes.as_ptr() as usize, bytes.len())
}

/// Strict YAML (02.48) as JSON, or why the text is refused (one message per problem).
fn parse(bytes: &[u8]) -> Result<Value, Vec<String>> {
    let text = std::str::from_utf8(bytes).map_err(|_| vec!["the file is not UTF-8".to_owned()])?;
    forge_core::yaml::parse_strict(text)
        .map(|parsed| parsed.value)
        .map_err(|e| e.problems.iter().map(ToString::to_string).collect())
}

impl Reader {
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

    /// Parses `texts` (each YAML text, with its JSON when the build made it) on every core, for the reads that
    /// follow.
    pub(crate) fn prepare(&mut self, texts: &[(&[u8], Option<&[u8]>)]) {
        let parsed = forge_core::parallel::map(texts, |(yaml, json)| match json.map(serde_json::from_slice) {
            Some(Ok(value)) => Ok(value),
            _ => parse(yaml),
        });
        self.parsed.extend(texts.iter().map(|(yaml, _)| key(yaml)).zip(parsed));
    }

    /// [`Reader::yaml`], taking the value parsed beforehand when there is one.
    pub(crate) fn yaml_of(&mut self, file: &FileRef, bytes: &[u8], issues: &mut Issues) -> Option<Value> {
        let parsed = match self.parsed.remove(&key(bytes)) {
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
                report(validator, &value, errors, file, issues);
                return None;
            }
        }
        match serde_json::from_value::<T>(value) {
            Ok(v) => Some(v),
            Err(e) => {
                issues.error(file, "", e.to_string());
                None
            }
        }
    }
}

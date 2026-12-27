//! The wire types: one serde + schemars type per file kind, exactly the YAML of the spec's Formats, every struct
//! closed (`deny_unknown_fields`). Private to the crate: the loader turns them into the domain types of
//! [`crate::model`] once, and nothing downstream sees them (ARCHITECTURE.md design rule 1).
//!
//! The JSON Schemas of [`crate::schemas`] are generated from these types, and the loader validates each file
//! against the same schema before deserialising it, so a schema and the loader never disagree (02.50).

pub(crate) mod call;
pub(crate) mod capability;
pub(crate) mod catalogue;
pub(crate) mod condition;
pub(crate) mod ecosystem;
pub(crate) mod file_test;
pub(crate) mod files;
pub(crate) mod pack;
pub(crate) mod policy;
pub(crate) mod project;
pub(crate) mod role;
pub(crate) mod rule;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod tool;

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde_json::Value;

use jsonschema::JsonType;
use jsonschema::error::{TypeKind, ValidationError, ValidationErrorKind};
use rayon::prelude::*;

use crate::fields::refusal;
use crate::fields::schema_of;
pub(crate) use crate::fields::{OneOrMany, True, marker, marker_unit, one_or_many, words};
use crate::issues::{FileRef, Issues};
pub(crate) use crate::source::Kind;
use crate::source::TreeFile;

impl Kind {
    /// The schema of its files; `None`: each data name has its own ([`crate::model::data::EngineData`]).
    pub(crate) fn schema(self) -> Option<Value> {
        Some(match self {
            Kind::Data => return None,
            Kind::Pack => schema_of::<pack::PackFile>(),
            Kind::Ecosystem => schema_of::<ecosystem::EcosystemFile>(),
            Kind::Rule => schema_of::<rule::RuleFile>(),
            Kind::Policy => schema_of::<policy::PolicyFile>(),
            Kind::Capability => schema_of::<capability::CapabilityFile>(),
            Kind::Catalogue => schema_of::<catalogue::CatalogueFile>(),
            Kind::Role => schema_of::<role::RoleFile>(),
            Kind::Tool => schema_of::<tool::ToolFile>(),
            Kind::Command => schema_of::<crate::model::command::Command>(),
            Kind::Setup => schema_of::<setup::SetupFile>(),
            Kind::Project => schema_of::<project::ProjectFile>(),
            Kind::Personal => schema_of::<project::PersonalFile>(),
        })
    }
}

/// Every schema error of `value`, as `(pointer, message)`.
/// - An undefined field is one error per field, at the field itself (02.49): jsonschema reports it at the object
///   holding it.
/// - A failed choice (`anyOf`/`oneOf`: an untagged or tagged enum) says nothing of why each branch failed: it is
///   replaced by the errors of the branch it was meant for ([`choice`]).
/// - An optional field's schema allows `null` too: "is not of type null" beside another error at the same place
///   says nothing, and is dropped.
pub(crate) fn schema_errors(validator: &jsonschema::Validator, value: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    validator.iter_errors(value).for_each(|e| leaves(&e, &mut out));
    let alone = |at: &str| out.iter().filter(|e| e.at == at).count() == 1;
    out.iter().filter(|e| !e.null || alone(&e.at)).map(|e| (e.at.clone(), e.message.clone())).collect()
}

/// One schema error to report.
struct Leaf {
    at: String,
    message: String,
    /// It only says the value is not `null`.
    null: bool,
    /// It is a field the form does not have.
    undefined: bool,
}

impl Leaf {
    fn of(at: &str, message: String) -> Leaf {
        Leaf { at: at.to_owned(), message, null: false, undefined: false }
    }
}

/// The errors to report of a failed choice at `at`: those of the branches the value is nearest to, by its form and then
/// by its fields; of several such branches, their deepest, which name the field actually wrong.
fn choice(at: &str, branches: &[Vec<ValidationError<'_>>]) -> Vec<Leaf> {
    let depth = |p: &str| p.matches('/').count();
    let other_form = |e: &ValidationError<'_>| {
        e.instance_path().as_str() == at && matches!(e.kind(), ValidationErrorKind::Type { .. })
    };
    // how far a branch is: of another form altogether, then by the fields it lacks or does not have
    let far = |errors: &[ValidationError<'_>], inside: &[Leaf]| {
        let fields = inside.iter().filter(|e| e.undefined && depth(&e.at) == depth(at) + 1 || e.at == at);
        (errors.iter().any(other_form), fields.count())
    };
    let read = |errors: &Vec<ValidationError<'_>>| {
        let mut inside = Vec::new();
        errors.iter().for_each(|e| leaves(e, &mut inside));
        (far(errors, &inside), inside)
    };
    let mut read: Vec<_> = branches.iter().map(read).filter(|(_, inside)| !inside.iter().all(|e| e.null)).collect();
    let nearest = read.iter().map(|(far, _)| *far).min();
    read.retain(|(far, _)| Some(*far) == nearest);
    if let [(_, only)] = &mut read[..] {
        return std::mem::take(only);
    }
    let mut inside: Vec<Leaf> = read.into_iter().flat_map(|(_, inside)| inside).collect();
    let deepest = inside.iter().map(|e| depth(&e.at)).max().unwrap_or(0);
    if deepest <= depth(at) {
        return vec![Leaf::of(at, "matches none of the accepted forms".into())];
    }
    inside.retain(|e| depth(&e.at) == deepest);
    inside
}

/// An error as the leaves to report: a choice's by its branches' leaves, an undefined field's per field.
fn leaves(e: &ValidationError<'_>, out: &mut Vec<Leaf>) {
    let at = e.instance_path().as_str();
    match e.kind() {
        ValidationErrorKind::AdditionalProperties { unexpected }
        | ValidationErrorKind::UnevaluatedProperties { unexpected } => out.extend(
            unexpected
                .iter()
                .map(|key| Leaf { undefined: true, ..Leaf::of(&crate::issues::ptr(at, key), undefined_field(key)) }),
        ),
        ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
            out.extend(choice(at, context));
        }
        kind => {
            let null = matches!(kind, ValidationErrorKind::Type { kind: TypeKind::Single(JsonType::Null) });
            out.push(Leaf { null, ..Leaf::of(at, e.to_string()) });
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

    /// Whether `file` is a bundled one, which this reader takes as checked when Forge was built.
    pub(crate) fn trusts(&self, file: &FileRef) -> bool {
        self.trust_bundled && file.origin() == crate::issues::Origin::Bundled
    }

    /// The files parsed beforehand and not read yet, but the bundled ones it trusts.
    pub(crate) fn checked(&self) -> impl Iterator<Item = (&FileRef, &Value)> {
        self.parsed.iter().filter(|(f, _)| !self.trusts(f)).filter_map(|(f, v)| Some((f, v.as_ref().ok()?)))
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
        self.read_raw(kind, file, bytes, issues).map(|(t, _)| t)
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
        let t = self.value(kind, file, &value, issues)?;
        Some((t, value))
    }

    /// A parsed value as `T`, the wire type of `kind`.
    pub(crate) fn value<T: DeserializeOwned>(
        &mut self,
        kind: Kind,
        file: &FileRef,
        value: &Value,
        issues: &mut Issues,
    ) -> Option<T> {
        let trusted = self.trusts(file);
        let validator = if trusted {
            None
        } else {
            self.validators.entry(kind).or_insert_with(|| jsonschema::validator_for(&kind.schema()?).ok()).as_ref()
        };
        if let Some(validator) = validator {
            let errors = schema_errors(validator, value);
            if !errors.is_empty() {
                for (at, message) in errors {
                    issues.error(file, at, message);
                }
                return None;
            }
        }
        match T::deserialize(value) {
            Ok(v) => Some(v),
            Err(_) => {
                refusal::<T>(value).into_iter().for_each(|(at, message)| issues.error(file, at, message));
                None
            }
        }
    }
}

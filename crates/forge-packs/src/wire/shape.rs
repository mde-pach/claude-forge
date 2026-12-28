//! What a schema refuses of a file, told to the person who writes it: each mistake once, at its own place, with what
//! may be written there.

use forge_core::template::means;
use jsonschema::JsonType;
use jsonschema::error::{TypeKind, ValidationError, ValidationErrorKind};
use serde_json::Value;

use crate::issues::ptr;

/// The most names or forms a message lists.
const LISTED: usize = 8;

/// Where a form names those it is made of: all of them, and those every value of it has.
const ANY: [&str; 3] = ["allOf", "anyOf", "oneOf"];
const ALWAYS: [&str; 1] = ["allOf"];

/// A schema, compiled.
pub(crate) struct Shape {
    schema: Value,
    validator: jsonschema::Validator,
}

/// One schema error to report.
#[derive(PartialEq)]
struct Leaf {
    at: String,
    says: Says,
}

#[derive(PartialEq)]
enum Says {
    /// The value is not `null`.
    NotNull(String),
    /// It is of another type.
    Type(String),
    /// The form has no such field: its name, and those the form has.
    Undefined(String, Vec<String>),
    /// Anything else.
    Other(String),
}

impl Says {
    /// How much it says of the value: beside another at the same place, one that says less is left out. An optional
    /// field's schema allows `null` too, and a word of a closed list has a type.
    fn weight(&self) -> u8 {
        match self {
            Says::NotNull(_) => 0,
            Says::Type(_) => 1,
            Says::Undefined(..) | Says::Other(_) => 2,
        }
    }

    fn message(self) -> String {
        match self {
            Says::NotNull(why) | Says::Type(why) | Says::Other(why) => why,
            Says::Undefined(key, takes) => {
                let refused = format!("{key} is not a field here (02.49)");
                match takes.iter().find(|name| means(&key, [name.as_str()])) {
                    Some(meant) => format!("{refused}: did you mean {meant}?"),
                    None if takes.is_empty() => refused,
                    None => format!("{refused}: it takes {}", listed(takes, ", ")),
                }
            }
        }
    }
}

/// `names` in a text, the first of them where they are many.
fn listed(mut names: Vec<String>, last: &str) -> String {
    if names.len() > LISTED {
        names.truncate(LISTED);
        return format!("{}, …", names.join(", "));
    }
    match names.split_last() {
        Some((end, rest)) if !rest.is_empty() => format!("{}{last}{end}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// What is wrong with a mapping in which one of `names` is written: none of them, or several.
fn chosen(e: &ValidationError<'_>, names: &[String]) -> Vec<Leaf> {
    let at = e.instance_path().as_str();
    let written = e.instance().as_object();
    let has = |name: &&String| written.is_some_and(|written| written.contains_key(*name));
    let both: Vec<String> = names.iter().filter(has).cloned().collect();
    let all = names.join(", ");
    let says = if both.is_empty() {
        let keys = written.into_iter().flat_map(|written| written.keys());
        let misspelt = keys.filter(|key| means(key, names.iter().map(String::as_str)));
        let undefined = |key: &String| Says::Undefined(key.clone(), names.to_vec());
        let misspelt: Vec<Leaf> = misspelt.map(|key| Leaf { at: ptr(at, key), says: undefined(key) }).collect();
        if !misspelt.is_empty() {
            return misspelt;
        }
        format!("one of these is written here: {all}")
    } else {
        format!("{} are written here: only one of {all} can be", listed(both, " and "))
    };
    vec![Leaf { at: at.to_owned(), says: Says::Other(says) }]
}

fn add(names: &mut Vec<String>, name: String) {
    if !names.contains(&name) {
        names.push(name);
    }
}

fn depth(at: &str) -> usize {
    at.matches('/').count()
}

impl Shape {
    pub(crate) fn new(schema: Value) -> Result<Shape, String> {
        let validator = jsonschema::validator_for(&schema).map_err(|e| e.to_string())?;
        Ok(Shape { schema, validator })
    }

    /// Every error of `value`, as `(pointer, message)`.
    /// - An undefined field is one error, at the field itself (02.49): jsonschema reports it at the object holding it.
    /// - A failed choice (`anyOf`/`oneOf`: an untagged or tagged enum) says nothing of why each branch failed: it is
    ///   replaced by the errors of the branch it was meant for ([`Shape::choice`]).
    pub(crate) fn errors(&self, value: &Value) -> Vec<(String, String)> {
        let mut out: Vec<Leaf> = Vec::new();
        let mut found = Vec::new();
        self.validator.iter_errors(value).for_each(|e| self.leaves(&e, &mut found));
        for leaf in found {
            // several forms can refuse one thing
            if out.contains(&leaf) {
                continue;
            }
            // each branch of a choice has its own fields
            let same = out.iter_mut().filter(|o| o.at == leaf.at).find_map(|o| match &mut o.says {
                Says::Undefined(_, takes) => Some(takes),
                _ => None,
            });
            match (same, leaf.says) {
                (Some(takes), Says::Undefined(_, more)) => more.into_iter().for_each(|name| add(takes, name)),
                (_, says) => out.push(Leaf { at: leaf.at, says }),
            }
        }
        let most = |at: &str| out.iter().filter(|e| e.at == at).map(|e| e.says.weight()).max();
        let kept: Vec<bool> = out.iter().map(|e| Some(e.says.weight()) == most(&e.at)).collect();
        out.into_iter().zip(kept).filter(|(_, kept)| *kept).map(|(e, _)| (e.at, e.says.message())).collect()
    }

    /// The errors to report of a failed choice at `at`: those of the branches the value is nearest to, by its form and
    /// then by its fields; of several such branches, their deepest, which name the field actually wrong.
    fn choice(&self, e: &ValidationError<'_>, branches: &[Vec<ValidationError<'_>>]) -> Vec<Leaf> {
        let at = e.instance_path().as_str();
        let other_form = |e: &ValidationError<'_>| {
            e.instance_path().as_str() == at && matches!(e.kind(), ValidationErrorKind::Type { .. })
        };
        // how far a branch is: of another form altogether, then by the fields it lacks or does not have
        let far = |errors: &[ValidationError<'_>], inside: &[Leaf]| {
            let undefined = |e: &Leaf| matches!(e.says, Says::Undefined(..)) && depth(&e.at) == depth(at) + 1;
            (errors.iter().any(other_form), inside.iter().filter(|e| undefined(e) || e.at == at).count())
        };
        let read = |errors: &Vec<ValidationError<'_>>| {
            let mut inside = Vec::new();
            errors.iter().for_each(|e| self.leaves(e, &mut inside));
            (far(errors, &inside), inside)
        };
        let null = |inside: &[Leaf]| inside.iter().all(|e| matches!(e.says, Says::NotNull(_)));
        let mut read: Vec<_> = branches.iter().map(read).filter(|(_, inside)| !null(inside)).collect();
        let nearest = read.iter().map(|(far, _)| *far).min();
        if read.len() > 1 && nearest.is_some_and(|(other_form, _)| other_form) {
            return vec![Leaf { at: at.to_owned(), says: Says::Other(self.none_of(e)) }];
        }
        // a mapping none of whose fields is one of a form, well or badly written, is of no form
        let strange = |inside: &[Leaf]| {
            let unknown = |key: &String| {
                inside.iter().any(|leaf| {
                    leaf.at == ptr(at, key)
                        && matches!(&leaf.says, Says::Undefined(_, takes) if !means(key, takes.iter().map(String::as_str)))
                })
            };
            e.instance().as_object().is_some_and(|written| !written.is_empty() && written.keys().all(unknown))
        };
        if read.len() > 1 && read.iter().all(|((other_form, _), inside)| *other_form || strange(inside)) {
            return vec![Leaf { at: at.to_owned(), says: Says::Other(self.none_of(e)) }];
        }
        read.retain(|(far, _)| Some(*far) == nearest);
        if let [(_, only)] = &mut read[..] {
            return std::mem::take(only);
        }
        let mut inside: Vec<Leaf> = read.into_iter().flat_map(|(_, inside)| inside).collect();
        let deepest = inside.iter().map(|e| depth(&e.at)).max().unwrap_or(0);
        if deepest <= depth(at) {
            return vec![Leaf { at: at.to_owned(), says: Says::Other(self.none_of(e)) }];
        }
        inside.retain(|e| depth(&e.at) == deepest);
        inside
    }

    /// An error as the leaves to report: a choice's by its branches' leaves, an undefined field's per field.
    fn leaves(&self, e: &ValidationError<'_>, out: &mut Vec<Leaf>) {
        let at = e.instance_path().as_str();
        if let Some(names) = self.fields_to_choose(e) {
            return out.extend(chosen(e, &names));
        }
        if let ValidationErrorKind::Required { property: Value::String(needed) } = e.kind()
            && let Some(holders) = self.needing(e, needed)
        {
            let why = |key: &str| Says::Other(format!("{key} goes beside {needed}, which is not written here"));
            return out.extend(holders.iter().map(|key| Leaf { at: ptr(at, key), says: why(key) }));
        }
        let says = match e.kind() {
            ValidationErrorKind::AdditionalProperties { unexpected }
            | ValidationErrorKind::UnevaluatedProperties { unexpected } => {
                let mut takes = Vec::new();
                let form = e.schema_path().as_str().rsplit_once('/').and_then(|(form, _)| self.schema.pointer(form));
                form.into_iter().for_each(|form| self.fields(form, &ANY, &mut takes));
                // a field of a part that is refused itself: jsonschema then knows none of the part's
                let mut always = Vec::new();
                form.into_iter().for_each(|form| self.fields(form, &ALWAYS, &mut always));
                let undefined = |key: &String| Says::Undefined(key.clone(), takes.clone());
                let unknown = unexpected.iter().filter(|key| !always.contains(key));
                return out.extend(unknown.map(|key| Leaf { at: ptr(at, key), says: undefined(key) }));
            }
            ValidationErrorKind::AnyOf { context } | ValidationErrorKind::OneOfNotValid { context } => {
                return out.extend(self.choice(e, context));
            }
            ValidationErrorKind::Type { kind: TypeKind::Single(JsonType::Null) } => Says::NotNull(e.to_string()),
            ValidationErrorKind::Type { .. } => Says::Type(self.of_no_type(e)),
            _ => Says::Other(e.to_string()),
        };
        out.push(Leaf { at: at.to_owned(), says });
    }

    /// The definition `form` refers to.
    fn referred(&self, form: &Value) -> Option<&Value> {
        self.schema.pointer(form.get("$ref")?.as_str()?.strip_prefix('#')?)
    }

    /// The fields `form` has, those of the forms it is made of among them, which it names under `parts`.
    fn fields(&self, form: &Value, parts: &[&str], out: &mut Vec<String>) {
        let own = form.get("properties").and_then(Value::as_object);
        own.into_iter().flat_map(|own| own.keys()).for_each(|name| add(out, name.clone()));
        let made_of = parts.iter().filter_map(|of| form.get(of)?.as_array()).flatten();
        made_of.chain(self.referred(form)).for_each(|part| self.fields(part, parts, out));
    }

    /// The fields of a choice that only says which is written: one of them (`oneOf` of `required`), or any.
    fn fields_to_choose(&self, e: &ValidationError<'_>) -> Option<Vec<String>> {
        let name = |form: &Value| {
            let only = form.as_object().filter(|form| form.len() == 1)?;
            Some(only.get("required")?.get(0)?.as_str()?.to_owned())
        };
        self.schema.pointer(e.schema_path().as_str())?.as_array()?.iter().map(name).collect()
    }

    /// The fields written that go beside `needed`, when that is why it is missed.
    fn needing(&self, e: &ValidationError<'_>, needed: &str) -> Option<Vec<String>> {
        let (path, written) = (e.schema_path().as_str(), e.instance().as_object()?);
        if let Some((_, key)) = path.strip_suffix("/required").and_then(|path| path.rsplit_once("/dependentSchemas/")) {
            return Some(vec![key.to_owned()]);
        }
        let needs = self.schema.pointer(path).filter(|_| path.ends_with("/dependentRequired"))?.as_object()?;
        let of = needs.iter().filter(|(key, needs)| {
            written.contains_key(*key) && needs.as_array().is_some_and(|needs| needs.iter().any(|n| n == needed))
        });
        Some(of.map(|(key, _)| key.clone()).collect())
    }

    /// The message of a value of another type than its form's.
    fn of_no_type(&self, e: &ValidationError<'_>) -> String {
        let form = e.schema_path().as_str().rsplit_once('/').and_then(|(form, _)| self.schema.pointer(form));
        let (mut forms, mut mappings) = (Vec::new(), Vec::new());
        form.into_iter().for_each(|form| self.forms(form, (&mut forms, &mut mappings)));
        forms.extend(mappings.into_iter().map(|of| format!("a mapping {of}")));
        if forms.is_empty() { e.to_string() } else { format!("{} is not {}", e.instance(), listed(forms, " or ")) }
    }

    /// The message of a value that has none of the forms of the choice `e` is about.
    fn none_of(&self, e: &ValidationError<'_>) -> String {
        let (mut forms, mut mappings) = (Vec::new(), Vec::new());
        let choice = self.schema.pointer(e.schema_path().as_str()).and_then(Value::as_array);
        choice.into_iter().flatten().for_each(|form| self.forms(form, (&mut forms, &mut mappings)));
        if let Some((first, more)) = mappings.split_first() {
            forms.push(format!("a mapping {first}"));
            forms.extend(more.iter().cloned());
        }
        if forms.is_empty() {
            return "none of the accepted forms".to_owned();
        }
        format!("none of the accepted forms: {}", listed(forms, " or "))
    }

    /// The forms a value of `form` is written in: texts, lists and the like, and, of a mapping, the fields it needs.
    fn forms(&self, form: &Value, out: (&mut Vec<String>, &mut Vec<String>)) {
        if let Some(form) = self.referred(form) {
            return self.forms(form, out);
        }
        let (plain, mappings) = out;
        if let Some(choice) = ["anyOf", "oneOf"].into_iter().find_map(|of| form.get(of)?.as_array()) {
            return choice.iter().for_each(|form| self.forms(form, (&mut *plain, &mut *mappings)));
        }
        // a value by release, or the value alone
        if let (Some(one), Some(other)) = (form.get("if"), form.get("else")) {
            return [one, other].into_iter().for_each(|form| self.forms(form, (&mut *plain, &mut *mappings)));
        }
        let words = form.get("enum").and_then(Value::as_array).map(Vec::as_slice);
        if let Some(words) = words.or_else(|| form.get("const").map(std::slice::from_ref)) {
            let word = |word: &Value| word.as_str().map_or_else(|| word.to_string(), str::to_owned);
            return words.iter().filter(|w| !w.is_null()).for_each(|w| add(plain, word(w)));
        }
        // a form told by the fields it needs has no type of its own
        let object = form.get("required").map(|_| Value::from("object"));
        let types = form.get("type").or(object.as_ref());
        let types = types.map_or(&[][..], |t| t.as_array().map_or(std::slice::from_ref(t), Vec::as_slice));
        for of in types.iter().filter_map(Value::as_str) {
            match of {
                "string" => add(plain, "a text".to_owned()),
                "integer" | "number" => add(plain, "a number".to_owned()),
                "boolean" => add(plain, "true or false".to_owned()),
                "array" => add(plain, "a list".to_owned()),
                "object" => {
                    let needs = form.get("required").and_then(Value::as_array).into_iter().flatten();
                    let needs: Vec<String> = needs.filter_map(|name| Some(name.as_str()?.to_owned())).collect();
                    let mut has = Vec::new();
                    self.fields(form, &ANY, &mut has);
                    add(
                        mappings,
                        match (needs.is_empty(), has.is_empty()) {
                            (false, _) => format!("with {}", listed(needs, " and ")),
                            (true, false) => format!("of {}", listed(has, ", ")),
                            (true, true) => "of names".to_owned(),
                        },
                    );
                }
                _ => {}
            }
        }
    }
}

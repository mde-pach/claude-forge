//! What a schema lets be written, told to a person: the fields of a form, and the forms of a value.

use jsonschema::error::ValidationError;
use serde_json::Value;

use super::{Shape, add, listed};

/// Where a form names those it is made of: all of them, and those every value of it has.
pub(super) const ANY: [&str; 3] = ["allOf", "anyOf", "oneOf"];
pub(super) const ALWAYS: [&str; 1] = ["allOf"];

impl Shape {
    /// The definition `form` refers to.
    fn referred(&self, form: &Value) -> Option<&Value> {
        self.schema.pointer(form.get("$ref")?.as_str()?.strip_prefix('#')?)
    }

    /// The fields `form` has, those of the forms it is made of among them, which it names under `parts`.
    pub(super) fn fields(&self, form: &Value, parts: &[&str], out: &mut Vec<String>) {
        let own = form.get("properties").and_then(Value::as_object);
        own.into_iter().flat_map(|own| own.keys()).for_each(|name| add(out, name.clone()));
        let made_of = parts.iter().filter_map(|of| form.get(of)?.as_array()).flatten();
        made_of.chain(self.referred(form)).for_each(|part| self.fields(part, parts, out));
    }

    /// The message of a value of another type than its form's.
    pub(super) fn of_no_type(&self, e: &ValidationError<'_>) -> String {
        let form = e.schema_path().as_str().rsplit_once('/').and_then(|(form, _)| self.schema.pointer(form));
        let (mut forms, mut mappings) = (Vec::new(), Vec::new());
        form.into_iter().for_each(|form| self.forms(form, (&mut forms, &mut mappings)));
        forms.extend(mappings.into_iter().map(|of| format!("a mapping {of}")));
        if forms.is_empty() { e.to_string() } else { format!("{} is not {}", e.instance(), listed(forms, " or ")) }
    }

    /// The message of a value that has none of the forms of the choice `e` is about.
    pub(super) fn none_of(&self, e: &ValidationError<'_>) -> String {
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
                "object" => add(mappings, self.mapping(form)),
                _ => {}
            }
        }
    }

    /// What a mapping of `form` is: with the fields it needs, else of those it has.
    fn mapping(&self, form: &Value) -> String {
        let needs = form.get("required").and_then(Value::as_array).into_iter().flatten();
        let needs: Vec<String> = needs.filter_map(|name| Some(name.as_str()?.to_owned())).collect();
        if !needs.is_empty() {
            return format!("with {}", listed(needs, " and "));
        }
        let mut has = Vec::new();
        self.fields(form, &ANY, &mut has);
        if has.is_empty() { "of names".to_owned() } else { format!("of {}", listed(has, ", ")) }
    }
}

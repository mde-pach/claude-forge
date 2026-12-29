//! What reads the packages of a manifest or of a lock (`read`, 03.77): where each is, and where it says its name and its
//! version.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use forge_core::keypath::{KeyPath, Segments};
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fields::{OneOrMany, True, many_of_text, marker, one_or_many};
use crate::issues::ptr;
use crate::model::code::Written;
use crate::model::holes::names;
use crate::model::reading::{Field, FieldPath, Fields, Item, KEY, NAME, blocks, items, read_lines, unix};
use crate::model::reference::{HOLE_KEY, Reference};
use crate::model::steps::Part;
use crate::model::values::Pattern;

names! {
    /// What the name of a package is made of: what is read of it, by field name.
    FieldHole,
}

/// What reads packages in a file (03.77): the values that are packages, or the lines naming them, and where each says
/// its name and its version; or the pack's code `C`, where these words cannot say it clearly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "PackageRead")]
pub struct PackageRead<C> {
    /// The values that are packages; left out, the whole text.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub key: Vec<KeyPath>,
    /// Only these parts of the text.
    #[serde(default)]
    pub within: Option<Part>,
    /// The forms of what names a package: from the start of a line, and over the next ones if need be. Every match that
    /// starts on the line counts. Its groups are `name` and `version`; any other is a field for `package` or
    /// `refers`. A match without a name is no package.
    #[serde(default, deserialize_with = "many_of_text", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub lines: Vec<Pattern>,
    /// Where a value says its `name` and its `version`: `.` is the value itself, `{key}` the key it is under,
    /// `{path}` the path of the file and `{stem}` its name without extension. Left out: its keys `name` and
    /// `version`. Any other name is a field for `package`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(with = "BTreeMap<String, Field>", extend("minProperties" = 1))]
    pub fields: BTreeMap<String, Field>,
    /// The name, where one field does not hold it: a text, made of the other fields if need be (`{group}:{artifact}`).
    #[serde(default)]
    pub package: Option<Template<FieldHole>>,
    /// The entry only names another one, which is read in its place: the first that holds. When there is no such entry,
    /// the package has no version.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<Reference>>")]
    pub refers: Vec<Reference>,
    /// It is the language or the package manager itself: no registry has it, no lock holds it.
    #[serde(default, deserialize_with = "marker", skip_serializing_if = "std::ops::Not::not")]
    #[schemars(with = "Option<True>")]
    pub toolchain: bool,
    /// The pack's code that reads it, where these words cannot.
    pub read_by: Option<C>,
}

/// Beside its name, what is read of a package, as a group of a line or as its own field.
const VERSION: &str = "version";

/// A package read where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPackage {
    /// Its name and its version, as written.
    pub written: Written,
    /// What the file writes of it: the value, or the line.
    pub value: Value,
    /// Where: the keys and list indices to it, and the index of its line in a text of several.
    pub at: Segments,
}

/// A file packages are read in.
#[derive(Clone, Copy)]
pub struct ReadFile<'r> {
    /// Its path.
    pub path: &'r str,
    /// It, parsed by its format; its text, whole, where no `key` is read.
    pub doc: &'r Value,
    /// The files of the project's root a reference names, parsed.
    pub root: &'r dyn Fn(&Reference) -> Vec<Rc<Value>>,
}

/// Why `{key}` stands for nothing.
const NO_KEY: &str = "`{key}` is what a wildcard of `key` matched, and a path here has no wildcard";

impl<C> PackageRead<C> {
    /// The same words, with the code `read_by` names.
    pub fn with_code<D>(self, read_by: Option<D>) -> PackageRead<D> {
        let PackageRead { key, within, lines, fields, package, refers, toolchain, read_by: _ } = self;
        PackageRead { key, within, lines, fields, package, refers, toolchain, read_by }
    }

    /// Whether a form of `lines` has the group `name`.
    fn has_group(&self, name: &str) -> bool {
        self.lines.iter().any(|form| form.groups().any(|g| g == name))
    }

    /// Whether nothing gives the `{key}` of a path: one of plain names finds its value under no key it could give.
    fn is_keyless(&self) -> bool {
        self.key.is_empty() || self.key.iter().any(|k| k.captures() == 0)
    }

    /// The fields `package` is made of.
    fn parts_of_name(&self) -> BTreeSet<&str> {
        self.package.iter().flat_map(Template::holes).map(FieldHole::as_str).collect()
    }

    /// Whether the field or the group `name` is something of a package, or of what it refers to.
    fn uses(&self, name: &str) -> bool {
        let refers =
            |r: &Reference| r.holes().any(|h| h == name) || r.by.as_ref().is_some_and(|by| by.to_string() == name);
        [NAME, VERSION].contains(&name) || self.parts_of_name().contains(name) || self.refers.iter().any(refers)
    }

    /// Each problem of its words together, with the pointer of the word.
    pub fn problems(&self) -> Vec<(String, String)> {
        if self.read_by.is_some() {
            return self.beside_code();
        }
        let refers = self.refers.iter().enumerate().flat_map(|(i, refers)| {
            let at = if self.refers.len() == 1 { "/refers".to_owned() } else { ptr("/refers", i) };
            self.problems_of_reference(refers).into_iter().map(move |why| (at.clone(), why))
        });
        let refers = refers.collect();
        let lines = self.problems_of_lines().into_iter().map(|why| ("/lines".to_owned(), why)).collect();
        [self.problems_of_place(), self.problems_of_fields(), refers, lines].concat()
    }

    /// The words beside `read_by`, which reads the packages alone.
    fn beside_code(&self) -> Vec<(String, String)> {
        let words = [
            ("/fields", !self.fields.is_empty()),
            ("/lines", !self.lines.is_empty()),
            ("/refers", !self.refers.is_empty()),
            ("/within", self.within.is_some()),
            ("/package", self.package.is_some()),
        ];
        let why = "`read_by` reads the packages: this says nothing beside it";
        words.into_iter().filter(|(_, said)| *said).map(|(at, _)| (at.to_owned(), why.to_owned())).collect()
    }

    /// What is wrong with where the packages are.
    fn problems_of_place(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if self.lines.is_empty() && self.key.is_empty() {
            let why = "`key` or `lines` says where the packages are, or `read_by` what reads them";
            out.push((String::new(), why.to_owned()));
        }
        if self.lines.is_empty() && self.within.is_some() {
            out.push(("/within".to_owned(), "it keeps the lines `lines` reads, and there are none".to_owned()));
        }
        out
    }

    /// What is wrong with the fields, and with the name `package` makes of them.
    fn problems_of_fields(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (name, field) in &self.fields {
            let at = ptr("/fields", name);
            if self.is_keyless() && field.at.contains(&FieldPath::Key) {
                out.push((at.clone(), NO_KEY.to_owned()));
            }
            if !self.uses(name) {
                let why = "it is nothing of a package: `name`, `version`, or a part `package` writes";
                out.push((at, why.to_owned()));
            }
        }
        let read =
            |name: &str| [NAME, VERSION].contains(&name) || self.fields.contains_key(name) || self.has_group(name);
        for name in self.parts_of_name().into_iter().filter(|name| !read(name)) {
            let why = format!("{{{name}}} is neither a field nor a named group of `lines`");
            out.push(("/package".to_owned(), why));
        }
        out
    }

    /// What is wrong with one of `refers`.
    fn problems_of_reference(&self, refers: &Reference) -> Vec<String> {
        let mut out = Vec::new();
        if refers.key.is_some() == refers.lines.is_some() {
            out.push("the entry is at a `key` or on `lines`: one of them says where".to_owned());
        }
        if refers.files.is_empty() && refers.key.is_some() == self.key.is_empty() {
            let why = "the same file is read by its keys or as a text, as the packages are: `files` names another";
            out.push(why.to_owned());
        }
        if self.is_keyless() && refers.holes().any(|h| h == HOLE_KEY) {
            out.push(NO_KEY.to_owned());
        }
        let is_read = |name: &str| name == HOLE_KEY || refers.has_group(name) || self.has_group(name);
        if let Some(other) = refers.holes().find(|h| !is_read(h)) {
            out.push(format!("{{{other}}} is neither {KEY} nor a named group of `matches`"));
        }
        out
    }

    /// What is wrong with the forms of `lines`.
    fn problems_of_lines(&self) -> Vec<String> {
        let named = self.package.is_some() || self.fields.contains_key(NAME);
        let mut out = Vec::new();
        for form in &self.lines {
            if let Some(other) = form.groups().find(|g| !self.uses(g)) {
                out.push(format!("the group {other} is nothing of a package: `name` or `version`"));
            }
            if !named && !form.groups().any(|g| g == NAME) {
                out.push("nothing names the package: a group `name`, `fields.name` or `package`".to_owned());
            }
        }
        out
    }

    /// The packages of `file`, in reading order.
    pub fn packages(&self, file: ReadFile<'_>, code: impl Fn(&C, &Value) -> Vec<Written>) -> Vec<ReadPackage> {
        let read = |item: &Item<'_>| match (&self.read_by, item.value) {
            (Some(by), value) => {
                let found = |written| ReadPackage { written, value: value.clone(), at: item.place.clone() };
                code(by, value).into_iter().map(found).collect()
            }
            (None, Value::String(text)) if !self.lines.is_empty() => self.of_text(item, text, file),
            (None, _) if !self.lines.is_empty() => Vec::new(),
            (None, value) => {
                // several ways of one package (Poetry's, by Python or platform): the first
                let first = value.as_array().and_then(|ways| ways.first()).unwrap_or(value);
                let written = (value.clone(), item.place.clone());
                self.package(&item.holding(first), &Fields::new(), written, file).into_iter().collect()
            }
        };
        let whole = [KeyPath::default()];
        let at = if self.key.is_empty() { &whole[..] } else { &self.key };
        items(file.doc, file.path, at, read).concat()
    }

    /// The packages the lines of `text`, the value of `item`, name.
    fn of_text(&self, item: &Item<'_>, text: &str, file: ReadFile<'_>) -> Vec<ReadPackage> {
        let whole = self.key.is_empty();
        let text = &*unix(text);
        let several = text.lines().nth(1).is_some();
        let (mut line, mut counted) = (0, 0);
        let mut out = Vec::new();
        for block in blocks(text, self.within.as_ref()) {
            for (at, found) in read_lines(&self.lines, text, block, |_| None) {
                line += text[counted..at].matches('\n').count();
                counted = at;
                let place = if whole || several { item.place.child(&line.to_string()) } else { item.place.clone() };
                let value = Value::String(text[at..].lines().next().unwrap_or_default().trim().to_owned());
                out.extend(found.iter().filter_map(|f| self.package(item, f, (value.clone(), place.clone()), file)));
            }
        }
        out
    }

    /// The package `item` is, written as `value` at `at`: what the groups of its line give, else its fields; `None`
    /// when nothing names it. One that refers to an entry has that entry in place of what refers to it, and no
    /// version when there is none.
    fn package(
        &self,
        item: &Item<'_>,
        line: &Fields,
        (value, at): (Value, Segments),
        file: ReadFile<'_>,
    ) -> Option<ReadPackage> {
        let mut led = self.refers.iter().filter_map(|r| Some((r, r.led(item, line)?))).peekable();
        let refers = led.peek().is_some();
        let entry = led.find_map(|(r, led)| {
            let entry = if r.files.is_empty() {
                r.entry(file.doc, &led)
            } else {
                (file.root)(r).iter().find_map(|doc| r.entry(doc, &led))
            };
            Some(r.put(entry?, item.value, line))
        });
        let (item, line) = match &entry {
            Some((value, line)) => (item.holding(value), line),
            None => (*item, line),
        };
        let field = |name: &str| {
            let said = || match self.fields.get(name) {
                Some(field) => item.field(field),
                None if [NAME, VERSION].contains(&name) => item.field(&own(name)),
                None => Vec::new(),
            };
            line.get(name).cloned().or_else(|| said().into_iter().next())
        };
        let name = match &self.package {
            Some(made) => made.try_fill(|h| field(h.as_str()).map(Cow::from).ok_or(())).ok(),
            None => field(NAME),
        };
        let version = field(VERSION).filter(|_| entry.is_some() || !refers);
        Some(ReadPackage { written: Written { name: name.filter(|n| !n.is_empty())?, version }, value, at })
    }
}

/// The key `name` of the value itself.
fn own(name: &str) -> Field {
    Field { at: KeyPath::parse(name).into_iter().map(FieldPath::Item).collect(), steps: Vec::new() }
}

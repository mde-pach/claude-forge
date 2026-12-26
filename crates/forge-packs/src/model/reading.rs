//! What a document or a text gives, read by the words a pack says it with: the values a key path reaches, the fields of
//! each, and the forms of a text's lines. A tool's findings (`findings`, 06.75, 06.76) and a manifest's or a lock's
//! packages (`read`, 03.76) are read here, and nowhere else.

use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_core::keypath::{KeyPath, scalar};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::model::values::Pattern;

/// What is read of one thing, by field name.
pub type Fields = BTreeMap<String, String>;

/// `{key}`, where a field's path is written.
const KEY: &str = "{key}";

/// Where a field of an item is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldPath {
    /// `<path>`: a key path in the item, `.` the item itself.
    Item(KeyPath),
    /// `^<path>`: a key path in the value that holds the item.
    Holder(KeyPath),
    /// `{key}`: the key the item was found under.
    Key,
}

impl<'de> Deserialize<'de> for FieldPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FieldPath, D::Error> {
        let text = String::deserialize(d)?;
        let path = |p: &str| KeyPath::parse(p).map_err(serde::de::Error::custom);
        match text.strip_prefix('^') {
            Some(holder) => path(holder).map(FieldPath::Holder),
            None if text.trim() == KEY => Ok(FieldPath::Key),
            None => path(&text).map(FieldPath::Item),
        }
    }
}

/// A value read as an item.
#[derive(Debug, Clone, Copy)]
pub struct Item<'v> {
    /// The value.
    pub value: &'v Value,
    /// The value that holds it.
    pub holder: &'v Value,
    /// The last key a wildcard of the path to it matched.
    pub key: Option<&'v str>,
}

impl Item<'_> {
    /// The texts the first of `paths` that gives any gives; none when none does.
    pub fn field(&self, paths: &[FieldPath]) -> Vec<String> {
        let texts = |v: &Value, path: &KeyPath| path.matches(v).iter().filter_map(|m| scalar(&m.value)).collect();
        let read = |path: &FieldPath| match path {
            FieldPath::Item(path) => texts(self.value, path),
            FieldPath::Holder(path) => texts(self.holder, path),
            FieldPath::Key => self.key.map(str::to_owned).into_iter().collect(),
        };
        paths.iter().map(read).find(|found: &Vec<String>| !found.is_empty()).unwrap_or_default()
    }
}

/// What the first of `forms` that matches `lines` at `at` reads there: its named groups, for each of its matches, and
/// how many lines after that one it took (one more for each `\n` it writes); `None` when none matches.
pub fn at_line(forms: &[Pattern], lines: &[&str], at: usize) -> Option<(Vec<Fields>, usize)> {
    forms.iter().find_map(|form| {
        let more = form.as_str().matches(r"\n").count();
        let shown = lines.get(at..=at + more)?;
        let shown = if more == 0 { Cow::Borrowed(shown[0]) } else { Cow::Owned(shown.join("\n")) };
        let found = form.all_fields(&shown);
        let owned = |f: Vec<(&str, &str)>| f.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
        (!found.is_empty()).then(|| (found.into_iter().map(owned).collect(), more))
    })
}

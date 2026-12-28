//! A runner's config edited to load the setup file and turn the random order on, by the config's kind: JSON (in
//! place, its formatting kept), TOML, or code (the keys first in the config's one object).

use forge_core::json_edit::JsonDoc;
use forge_core::keypath::Segments;
use forge_core::pattern::{Pattern, escape};
use serde_json::Value;

use super::{CreatedHole, Edits};

/// Whether a config edit loads the setup file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    /// It adds the setup file.
    Setup,
    /// It does not.
    Not,
}

/// Whether a config edit turns the random order on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    /// It turns it on.
    Shuffle,
    /// It does not.
    Kept,
}

/// A config edit: its new text, whether it loads the setup file and whether it turns the random order on.
#[derive(Debug, Clone)]
pub(super) struct RunnerEdit {
    pub(super) text: String,
    pub(super) load: Load,
    pub(super) order: Order,
}

impl Load {
    fn of(load: Option<&str>) -> Load {
        if load.is_some() { Load::Setup } else { Load::Not }
    }
}

impl Order {
    /// The order, kept where the config already `set` it.
    fn unless(self, set: bool) -> Order {
        if self == Order::Shuffle && !set { Order::Shuffle } else { Order::Kept }
    }
}

/// A runner's config (`text`, `None`: there is none) with its setup file loaded and a random order on, as `edit`
/// says, where it has neither: by the file's kind, JSON, TOML or code.
pub(super) fn with_runner_setup(
    file: &str,
    text: Option<&str>,
    edit: &Edits,
    load: Option<&str>,
    order: Order,
) -> Option<RunnerEdit> {
    if file.ends_with(".json") {
        let under = edit.under.get(file).map(String::as_str);
        return json_runner(text.unwrap_or(""), under, edit, load, order);
    }
    if file.ends_with(".toml") {
        return toml_runner(text.unwrap_or(""), edit, load, order);
    }
    code_runner(text, edit, load, order)
}

/// A key path's member in code: `a.b` with `v` is `a: { b: v }`.
fn code_member(path: &Segments, value: &str) -> String {
    let parts = path.segments();
    let mut m = value.to_owned();
    for (i, p) in parts.iter().enumerate().rev() {
        m = if i + 1 == parts.len() { format!("{p}: {m}") } else { format!("{p}: {{ {m} }}") };
    }
    m
}

/// The members to add; `None` when there is none.
fn members(edit: &Edits, load: Option<&str>, order: Order) -> Option<Vec<String>> {
    let mut items = Vec::new();
    if let Some(s) = load {
        items.push(code_member(&edit.setup, &format!("[\"{s}\"]")));
    }
    if order == Order::Shuffle {
        items.push(code_member(&edit.shuffle, "true"));
    }
    (!items.is_empty()).then_some(items)
}

#[expect(clippy::disallowed_methods, reason = "the expression is a key's name, escaped")]
fn code_runner(text: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let Some(t) = text else {
        // a created config: the members on lines of their own, where `{members}` is
        let created = edit.created.as_ref()?;
        let items = members(edit, load, order)?;
        created.holes().next()?;
        let text = created.fill_lines(&items, |CreatedHole::Members, item| Some(format!("{},", item?).into()));
        return Some(RunnerEdit { text, load: Load::of(load), order });
    };
    let word = |w: &str| Pattern::new(&format!(r"\b{}\b", escape(w))).is_ok_and(|r| r.is_match(t));
    if edit.skip.iter().any(|k| word(k)) {
        return None;
    }
    let at = single_end(edit.object.as_ref()?, t)?;
    let has = |path: &Segments| path.segments().iter().any(|s| word(s));
    let load = load.filter(|_| !has(&edit.setup));
    let order = order.unless(has(&edit.shuffle));
    let items = members(edit, load, order)?;
    Some(RunnerEdit { text: insert_members(t, at, &items), load: Load::of(load), order })
}

fn toml_runner(text: &str, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    use forge_core::toml_doc::{rendered, set, table_mut};
    use toml_edit::{Array, DocumentMut};
    let mut doc: DocumentMut = text.parse().ok()?;
    // a data config names each setting by one key
    let ([setup], [shuffle]) = (edit.setup.segments(), edit.shuffle.segments()) else { return None };
    let t = table_mut(doc.as_table_mut(), edit.table.as_ref()?)?;
    if edit.skip.iter().any(|k| t.contains_key(k)) {
        return None;
    }
    let load = load.filter(|_| !t.contains_key(setup));
    let order = order.unless(t.contains_key(shuffle));
    if load.is_none() && order == Order::Kept {
        return None;
    }
    if let Some(s) = load {
        let a: Array = [s].into_iter().collect();
        set(t, setup, a.into());
    }
    if order == Order::Shuffle {
        set(t, shuffle, true.into());
    }
    let mut out = rendered(&doc, text);
    if text.is_empty() {
        out = out.trim_start().to_owned();
    }
    Some(RunnerEdit { text: out, load: Load::of(load), order })
}

/// The edit on JSON, in place. `under`: the key of the object the settings go in (added when absent), else the root.
fn json_runner(text: &str, under: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let mut doc = JsonDoc::parse(Some(text)).ok()?;
    let at = Segments::new(under);
    if doc.get(&at).is_some_and(|v| !v.is_object()) || edit.skip.iter().any(|k| doc.get(&at.child(k)).is_some()) {
        return None;
    }
    let (list, on) = (at.join(&edit.setup), at.join(&edit.shuffle));
    let load = match doc.get(&list) {
        None | Some(Value::Array(_)) => load.filter(|s| !doc.has_item(&list, &Value::from(*s))),
        Some(_) => None,
    };
    let order = order.unless(doc.get(&on).is_some());
    if load.is_none() && order == Order::Kept {
        return None;
    }
    if let Some(s) = load {
        // before the project's own setup files
        doc.prepend(&list, &Value::from(s)).ok()?;
    }
    if order == Order::Shuffle {
        doc.set_absent(&on, &Value::Bool(true)).ok()?;
    }
    Some(RunnerEdit { text: doc.text().to_owned(), load: Load::of(load), order })
}

/// Where the one match of `pattern` in `text` ends; `None` when there is none or several.
fn single_end(pattern: &Pattern, text: &str) -> Option<usize> {
    let mut found = pattern.find_iter(text);
    let first = found.next()?;
    found.next().is_none().then_some(first.end())
}

/// `t` with `items` inserted as the first members of the object whose opening bracket ends at `at`: on lines of their
/// own, indented as the next line, when the members are on lines of their own; inline otherwise.
fn insert_members(t: &str, at: usize, items: &[String]) -> String {
    let rest = &t[at..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let next = &rest[spaces..];
    let (insert, skip) = if next.starts_with('}') {
        (format!(" {} ", items.join(", ")), spaces)
    } else if next.starts_with(['\r', '\n']) {
        let line = next.trim_start_matches(['\r', '\n']);
        let mut indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if line.trim_start().starts_with('}') {
            indent.push_str("  ");
        }
        (items.iter().map(|i| format!("\n{indent}{i},")).collect(), 0)
    } else {
        (format!(" {},", items.join(", ")), 0)
    };
    format!("{}{insert}{}", &t[..at], &t[at + skip..])
}

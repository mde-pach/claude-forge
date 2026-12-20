//! A runner's config edited to load the setup file and turn the random order on, by the config's kind: JSON (in
//! the text, its formatting kept, then checked), TOML, or code (the keys first in the config's one object).

use forge_core::keypath::Segments;
use regex::Regex;
use serde_json::{Value, json};

use super::Edits;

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

/// A config edit: its new text, and what it added.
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

/// The members to add, and what they do.
fn members(edit: &Edits, load: Option<&str>, order: Order) -> Option<(Vec<String>, Load)> {
    let mut items = Vec::new();
    if let Some(s) = load {
        items.push(code_member(&edit.setup, &format!("[\"{s}\"]")));
    }
    if order == Order::Shuffle {
        items.push(code_member(&edit.shuffle, "true"));
    }
    (!items.is_empty()).then_some((items, Load::of(load)))
}

fn code_runner(text: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let Some(t) = text else {
        // a created config: the members on lines of their own, where `{members}` is
        let created = edit.created.as_deref()?;
        let (items, l) = members(edit, load, order)?;
        let line = created.lines().find(|l| l.contains("{members}"))?;
        let indent = &line[..line.len() - line.trim_start().len()];
        let block: String = items.iter().map(|i| format!("{indent}{i},\n")).collect();
        return Some(RunnerEdit { text: created.replace(&format!("{line}\n"), &block), load: l, order });
    };
    let word = |w: &str| Regex::new(&format!(r"\b{}\b", regex::escape(w))).is_ok_and(|r| r.is_match(t));
    if edit.skip.iter().any(|k| word(k)) {
        return None;
    }
    let at = single_end(edit.object.as_deref()?, t)?;
    let has = |path: &Segments| path.segments().iter().any(|s| word(s));
    let load = load.filter(|_| !has(&edit.setup));
    let order = order.unless(has(&edit.shuffle));
    let (items, l) = members(edit, load, order)?;
    Some(RunnerEdit { text: insert_members(t, at, &items, ","), load: l, order })
}

fn toml_runner(text: &str, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    use toml_edit::{Array, DocumentMut, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    // a data config names each setting by one key
    let ([setup], [shuffle]) = (edit.setup.segments(), edit.shuffle.segments()) else { return None };
    let t = forge_core::toml_doc::table_mut(doc.as_table_mut(), edit.table.as_ref()?)?;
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
        t.insert(setup, value(a));
    }
    if order == Order::Shuffle {
        t.insert(shuffle, value(true));
    }
    let mut out = doc.to_string();
    if text.is_empty() {
        out = out.trim_start().to_owned();
    }
    Some(RunnerEdit { text: out, load: Load::of(load), order })
}

/// The edit on JSON, made in the text (its formatting kept) and then checked: the file must parse to what it was,
/// with only these keys added. `under`: the key of the object the settings go in (added when absent), else the
/// root.
fn json_runner(text: &str, under: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let before: Value = serde_json::from_str(text).ok()?;
    let root = before.as_object()?;
    let cfg = match under.map(|key| root.get(key)) {
        Some(Some(Value::Object(o))) => Some(o),
        Some(Some(_)) => return None,
        Some(None) => None,
        None => Some(root),
    };
    if cfg.is_some_and(|c| edit.skip.iter().any(|k| c.contains_key(k))) {
        return None;
    }
    // a data config names each setting by one key
    let ([list_key], [on_key]) = (edit.setup.segments(), edit.shuffle.segments()) else { return None };
    let (list_key, on_key) = (list_key.as_str(), on_key.as_str());
    let list = cfg.and_then(|c| c.get(list_key));
    let load = match list {
        None => load,
        Some(Value::Array(a)) => load.filter(|s| !a.iter().any(|x| x.as_str() == Some(*s))),
        Some(_) => None,
    };
    let order = order.unless(cfg.is_some_and(|c| c.contains_key(on_key)));
    if load.is_none() && order == Order::Kept {
        return None;
    }
    let mut want = before.clone();
    let target = match under {
        Some(key) => want.as_object_mut()?.entry(key).or_insert_with(|| json!({})),
        None => &mut want,
    };
    let t = target.as_object_mut()?;
    if let Some(s) = load {
        match t.get_mut(list_key) {
            Some(Value::Array(a)) => a.insert(0, json!(s)),
            _ => {
                t.insert(list_key.into(), json!([s]));
            }
        }
    }
    if order == Order::Shuffle {
        t.insert(on_key.into(), json!(true));
    }
    // the file goes first in an existing list, else in a new key
    let in_list = matches!(list, Some(Value::Array(_)));
    let new_list = load.filter(|_| !in_list).map(|s| format!("{}: [{}]", quoted(list_key), quoted(s)));
    let new_on = (order == Order::Shuffle).then(|| format!("{}: true", quoted(on_key)));
    let new_keys: Vec<String> = new_list.into_iter().chain(new_on).collect();
    let first = load.filter(|_| in_list).map(|s| (list_key, s));
    let out = json_insert(text, under.map(|key| (key, cfg.is_some())), first, &new_keys)?;
    let after: Value = serde_json::from_str(&out).ok()?;
    (after == want).then_some(RunnerEdit { text: out, load: Load::of(load), order })
}

/// JSON `text` with `first` (a list's key, an item) put first in that list, and `new_keys` added: to the object
/// `under` names (with whether it exists; created as the root's first member where it does not), else to the root.
fn json_insert(
    text: &str,
    under: Option<(&str, bool)>,
    first: Option<(&str, &str)>,
    new_keys: &[String],
) -> Option<String> {
    let mut out = text.to_owned();
    if let Some((key, s)) = first {
        let at = single_end(&format!(r#"{}\s*:\s*\["#, regex::escape(&quoted(key))), &out)?;
        out = insert_members(&out, at, &[quoted(s)], "");
    }
    if new_keys.is_empty() {
        return Some(out);
    }
    let at = match under {
        Some((key, false)) => {
            // a new object, as the root's first member
            let inner = format!("{}: {{{}}}", quoted(key), new_keys.join(", "));
            return Some(insert_members(&out, out.find('{')? + 1, &[inner], ""));
        }
        Some((key, true)) => single_end(&format!(r#"{}\s*:\s*\{{"#, regex::escape(&quoted(key))), &out)?,
        None => out.find('{')? + 1,
    };
    Some(insert_members(&out, at, new_keys, ""))
}

/// A JSON string literal.
fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Where the one match of `pattern` in `text` ends; `None` when there is none or several.
fn single_end(pattern: &str, text: &str) -> Option<usize> {
    let re = Regex::new(pattern).ok()?;
    let mut found = re.find_iter(text);
    let first = found.next()?;
    found.next().is_none().then_some(first.end())
}

/// `t` with `items` inserted as the first members of the object or array whose opening bracket ends at `at`: on
/// lines of their own, indented as the next line, when the members are on lines of their own; inline otherwise.
/// `sep` follows the last one in an object with no other member (`","`; JSON's last member takes none).
fn insert_members(t: &str, at: usize, items: &[String], sep: &str) -> String {
    let rest = &t[at..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let next = &rest[spaces..];
    let (insert, skip) = if next.starts_with(['}', ']']) {
        (format!(" {} ", items.join(", ")), spaces)
    } else if next.starts_with('\n') || next.starts_with("\r\n") {
        let line = next.trim_start_matches(['\r', '\n']);
        let mut indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if line.trim_start().starts_with(['}', ']']) {
            indent.push_str("  ");
            let last = items.len().saturating_sub(1);
            let text: String = items
                .iter()
                .enumerate()
                .map(|(i, x)| format!("\n{indent}{x}{}", if i < last { "," } else { sep }))
                .collect();
            (text, 0)
        } else {
            (items.iter().map(|i| format!("\n{indent}{i},")).collect(), 0)
        }
    } else {
        (format!(" {},", items.join(", ")), 0)
    };
    format!("{}{insert}{}", &t[..at], &t[at + skip..])
}

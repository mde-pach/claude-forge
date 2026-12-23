//! A YAML file edited in place, at the places the parser gives ([`crate::yaml::locate`]): entries added to a block
//! mapping or list, one entry replaced or taken out. Everything else keeps its bytes: comments, order, quotes, line
//! endings. An edit that has no place (a flow-style collection holding something, a scalar where a collection goes) or
//! whose result would not read back with everything the file held is refused (`None`), never written.

use serde_json::Value;

use crate::lines::splice;
use crate::yaml::{Kind, Member, Node, locate, parse_lenient};

/// The line (from 0) holding the byte `offset`.
fn line_at(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset].iter().filter(|b| **b == b'\n').count()
}

/// The column of the byte `offset`, in bytes.
fn column(text: &str, offset: usize) -> usize {
    offset - text[..offset].rfind('\n').map_or(0, |n| n + 1)
}

/// The one document of `text`; `None` when it is not YAML or holds several.
fn value(text: &str) -> Option<Value> {
    let mut docs = parse_lenient(text).ok()?.into_iter();
    let first = docs.next().unwrap_or(Value::Null);
    docs.next().is_none().then_some(first)
}

/// Whether `after` still says everything `before` does: its keys and items, in their places.
fn kept(before: &Value, after: &Value) -> bool {
    match (before, after) {
        (Value::Null, _) => true,
        (Value::Object(b), Value::Object(a)) => b.iter().all(|(k, v)| a.get(k).is_some_and(|x| kept(v, x))),
        (Value::Array(b), Value::Array(a)) => a.len() >= b.len() && b.iter().zip(a).all(|(x, y)| kept(x, y)),
        (Value::Object(b), _) => b.is_empty(),
        (Value::Array(b), _) => b.is_empty(),
        (b, a) => b == a,
    }
}

/// The value at `path`, as deep as it goes: the keys still missing, the node, and where the key holding it starts.
fn walk<'n, 'p>(root: &'n Node, path: &'p [String]) -> (&'p [String], &'n Node, Option<&'n Member>) {
    let (mut left, mut node, mut holder) = (path, root, None);
    while let ([key, rest @ ..], Kind::Map(members)) = (left, &node.kind) {
        let Some(m) = members.iter().find(|m| m.key == *key) else { break };
        (left, node, holder) = (rest, &m.value, Some(m));
    }
    (left, node, holder)
}

/// `text` with `entry` (its lines, without indentation) added at the end of the mapping or list at the key path
/// `path`, the missing keys on the way added; an empty text is a new file.
pub fn append<S: AsRef<str>>(text: &str, path: &[String], entry: &[S]) -> Option<String> {
    let before = value(text)?;
    let root = locate(text)?;
    let (missing, node, holder) = walk(&root, path);
    // `[]` and `{}` hold nothing: the entries take their place
    let (text, empty) = match &node.kind {
        Kind::Scalar if node.at.is_empty() => (text.to_owned(), true),
        Kind::List(items) if node.flow && items.is_empty() => (without(text, node), true),
        Kind::Map(members) if node.flow && members.is_empty() => (without(text, node), true),
        Kind::List(_) | Kind::Map(_) if !node.flow => (text.to_owned(), false),
        _ => return None,
    };
    let indent = match holder {
        _ if !empty => column(&text, node.at.start),
        Some(m) => column(&text, m.at.start) + 2,
        None => 0,
    };
    let lines: Vec<&str> = text.lines().collect();
    let at = match holder {
        None => lines.len(),
        Some(m) => {
            let last = if empty { m.at.start } else { node.at.end.saturating_sub(1) };
            after_comments(&lines, line_at(&text, last) + 1, column(&text, m.at.start))
        }
    };
    let mut added: Vec<String> =
        missing.iter().enumerate().map(|(i, k)| format!("{}{k}:", " ".repeat(indent + 2 * i))).collect();
    let pad = " ".repeat(indent + 2 * missing.len());
    added.extend(entry.iter().map(|l| format!("{pad}{}", l.as_ref())));
    let out = splice(&text, at..at, &added);
    let now = value(&out)?;
    let holds = path.iter().try_fold(&now, |v, k| v.get(k)).is_some_and(|v| !v.is_null());
    (holds && kept(&before, &now)).then_some(out)
}

/// `text` without `node`'s own characters and the spaces before them.
fn without(text: &str, node: &Node) -> String {
    format!("{}{}", text[..node.at.start].trim_end_matches([' ', '\t']), &text[node.at.end..])
}

/// The line after the comments that follow line `from` and are indented deeper than `column`: they are the block's.
fn after_comments(lines: &[&str], from: usize, column: usize) -> usize {
    let mut at = from;
    for (i, l) in lines.iter().enumerate().skip(from) {
        let t = l.trim_start();
        if t.starts_with('#') && l.len() - t.len() > column {
            at = i + 1;
        } else if !t.is_empty() {
            break;
        }
    }
    at
}

/// `text` with `line` (`key: value`) added to each mapping of the block list at the top-level key `list` that lacks
/// `key`: after the item's last line, at its keys' column.
pub fn add_to_items(text: &str, list: &str, key: &str, line: &str) -> Option<String> {
    let before = value(text)?;
    let root = locate(text)?;
    let path = [list.to_owned()];
    let ([], Node { kind: Kind::List(items), .. }, _) = walk(&root, &path) else { return None };
    let mut out = text.to_owned();
    for item in items.iter().rev() {
        let Kind::Map(members) = &item.kind else { return None };
        if members.iter().any(|m| m.key == key) {
            continue;
        }
        if item.flow {
            return None;
        }
        let after = line_at(text, item.at.end.saturating_sub(1)) + 1;
        out = splice(&out, after..after, &[format!("{}{line}", " ".repeat(column(text, item.at.start)))]);
    }
    let now = value(&out)?;
    let all = now.get(list)?.as_array()?;
    (all.len() == items.len() && all.iter().all(|i| i.get(key).is_some()) && kept(&before, &now)).then_some(out)
}

/// The entry at `path` of a block mapping, its key's name, and how many entries the mapping has.
fn entry<'n>(root: &'n Node, path: &[String]) -> Option<(&'n Member, usize)> {
    let (_, parents) = path.split_last()?;
    let ([], Node { kind: Kind::Map(siblings), flow: false, .. }, _) = walk(root, parents) else { return None };
    let ([], _, Some(member)) = walk(root, path) else { return None };
    Some((member, siblings.len()))
}

/// Whether `now` is `before` but for the entry at `path`.
fn same_but(before: Value, now: &str, path: &[String]) -> Option<bool> {
    let without = |mut doc: Value| -> Option<Value> {
        let (last, parents) = path.split_last()?;
        let at = parents.iter().try_fold(&mut doc, |v, k| v.get_mut(k))?;
        if let Value::Object(m) = at {
            m.remove(last);
        }
        Some(doc)
    };
    Some(without(before)? == without(value(now)?)?)
}

/// `text` with the entry at `path` of a block mapping written as `line` (`key: value`); a comment after it stays.
pub fn replace(text: &str, path: &[String], line: &str) -> Option<String> {
    let root = locate(text)?;
    let (member, _) = entry(&root, path)?;
    let out = format!("{}{line}{}", &text[..member.at.start], &text[member.at.end..]);
    same_but(value(text)?, &out, path)?.then_some(out)
}

/// `text` without the lines of the entry at `path` of a block mapping, which is left as `{}` when it held no other.
pub fn remove(text: &str, path: &[String]) -> Option<String> {
    let root = locate(text)?;
    let (member, count) = entry(&root, path)?;
    let lines = line_at(text, member.at.start)..line_at(text, member.at.end.saturating_sub(1)) + 1;
    let mut out = splice::<&str>(text, lines, &[]);
    if count == 1 {
        let (_, parents) = path.split_last()?;
        let (_, _, Some(holder)) = walk(&root, parents) else { return None };
        let colon = holder.at.start + text[holder.at.start..].find(':')? + 1;
        out.insert_str(colon, " {}");
    }
    same_but(value(text)?, &out, path)?.then_some(out)
}

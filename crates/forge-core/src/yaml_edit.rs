//! A YAML file edited in place, at the places the parser gives ([`crate::yaml_tree::locate`]): entries added to
//! a mapping or list, one entry replaced or taken out. Everything else keeps its bytes: comments, order, quotes, line endings. An
//! edit that has no place (an entry of several lines in a collection written on one, a scalar where a collection goes)
//! or whose result does not read back as exactly what the file said with that edit is refused (`None`), never written.

use serde_json::{Map, Value};

use crate::lines::splice;
use crate::tree::Kind;
use crate::yaml::parse_lenient;
use crate::yaml_tree::{Member, Node, locate};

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

/// `doc` with what `entry` says added to the mapping or list at `path`, the keys on the way made; `None` when something
/// else is there, or has a key of `entry` already.
fn with_entry(mut doc: Value, path: &[String], entry: Value) -> Option<Value> {
    let empty = |v: &Value| match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        _ => false,
    };
    let mut at = &mut doc;
    for key in path {
        if empty(at) {
            *at = Value::Object(Map::new());
        }
        at = at.as_object_mut()?.entry(key).or_insert(Value::Null);
    }
    match (at, entry) {
        (at, entry) if empty(at) => *at = entry,
        (Value::Array(items), Value::Array(more)) => items.extend(more),
        (Value::Object(members), Value::Object(more)) => {
            for (k, v) in more {
                if members.insert(k, v).is_some() {
                    return None;
                }
            }
        }
        _ => return None,
    }
    Some(doc)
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
    let said = value(&entry.iter().map(|l| format!("{}\n", l.as_ref())).collect::<String>())?;
    let expected = with_entry(value(text)?, path, said)?;
    let root = locate(text)?;
    let (missing, node, holder) = walk(&root, path);
    if let (true, [], [line], Kind::Map(members)) = (node.flow, missing, entry, &node.kind)
        && let Some(last) = members.last()
    {
        let out = format!("{}, {}{}", &text[..last.at.end], line.as_ref(), &text[last.at.end..]);
        return (value(&out)? == expected).then_some(out);
    }
    // `[]` and `{}` hold nothing: the entries take their place
    let (text, empty) = match &node.kind {
        Kind::Scalar(()) if node.at.is_empty() => (text.to_owned(), true),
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
    (value(&out)? == expected).then_some(out)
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
    let mut expected = value(text)?;
    let added = value(line)?.get(key)?.clone();
    for item in expected.get_mut(list)?.as_array_mut()? {
        item.as_object_mut()?.entry(key).or_insert_with(|| added.clone());
    }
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
    (value(&out)? == expected).then_some(out)
}

/// The mapping holding the entry at `path`, its entries, and which one it is.
fn entry<'n>(root: &'n Node, path: &[String]) -> Option<(&'n Node, &'n [Member], usize)> {
    let (last, parents) = path.split_last()?;
    let ([], holder, _) = walk(root, parents) else { return None };
    let Kind::Map(members) = &holder.kind else { return None };
    Some((holder, members, members.iter().position(|m| m.key == *last)?))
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

/// `text` with the entry at `path` of a mapping written as `line` (`key: value`); a comment after it stays.
pub fn replace(text: &str, path: &[String], line: &str) -> Option<String> {
    let root = locate(text)?;
    let (_, members, i) = entry(&root, path)?;
    let at = &members[i].at;
    let out = format!("{}{line}{}", &text[..at.start], &text[at.end..]);
    same_but(value(text)?, &out, path)?.then_some(out)
}

/// `text` without the entry at `path` of a mapping, its lines with it in a block one, which is left as `{}` when it
/// held no other.
pub fn remove(text: &str, path: &[String]) -> Option<String> {
    let root = locate(text)?;
    let (holder, members, i) = entry(&root, path)?;
    let at = &members[i].at;
    let out = if holder.flow {
        let (from, to) = match (i.checked_sub(1).map(|p| members[p].at.end), members.get(i + 1)) {
            (_, Some(next)) => (at.start, next.at.start),
            (Some(before), None) => (before, at.end),
            (None, None) => (at.start, at.end),
        };
        format!("{}{}", &text[..from], &text[to..])
    } else {
        let lines = line_at(text, at.start)..line_at(text, at.end.saturating_sub(1)) + 1;
        let mut out = splice::<&str>(text, lines, &[]);
        if members.len() == 1 {
            let (_, parents) = path.split_last()?;
            let (_, _, Some(holder)) = walk(&root, parents) else { return None };
            let colon = holder.at.start + text[holder.at.start..].find(':')? + 1;
            out.insert_str(colon, " {}");
        }
        out
    };
    same_but(value(text)?, &out, path)?.then_some(out)
}

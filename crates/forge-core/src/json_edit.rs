//! A JSON(C) object document edited in place (10.15, 10.16, 10.19): each edit changes one span of the positional
//! parse, so comments, key order and the rest of the file stay as written. Apply's settings entries and the JSON
//! dialect's edits (include, owned keys, removal) go through it, each at a key path's [`Segments`].

use crate::jsonc::{self, Node};
use crate::keypath::Segments;
use serde_json::Value;

/// A JSON(C) text that apply cannot edit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JsonEditError {
    /// It does not parse.
    #[error("it is not JSON: {0}")]
    Parse(String),
    /// It is not an object, or a value on the path is not the container the entry needs.
    #[error("{0}")]
    Shape(String),
}

/// One JSON(C) object document, edited in place.
#[derive(Debug, Clone)]
pub struct JsonDoc {
    text: String,
}

fn parse(text: &str) -> Result<Node, JsonEditError> {
    jsonc::parse_tree(text).map_err(|e| JsonEditError::Parse(e.to_string()))
}

fn node_at<'n>(root: &'n Node, segs: &[String]) -> Option<&'n Node> {
    segs.iter().try_fold(root, |at, k| at.get(k))
}

/// The leading whitespace of the line holding `offset`.
fn line_indent(text: &str, offset: usize) -> &str {
    let start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[start..];
    let n = line.len() - line.trim_start_matches([' ', '\t']).len();
    &line[..n]
}

/// The file's indentation unit: the first indented line's whitespace, else two spaces.
fn unit(text: &str) -> String {
    text.lines()
        .find_map(|l| {
            let n = l.len() - l.trim_start_matches([' ', '\t']).len();
            (n > 0 && n < l.len()).then(|| l[..n].to_owned())
        })
        .unwrap_or_else(|| "  ".to_owned())
}

/// A value's text, pretty-printed with `unit`, continuation lines indented by `indent`.
fn value_text(v: &Value, unit: &str, indent: &str) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(unit.as_bytes());
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    if serde::Serialize::serialize(v, &mut ser).is_err() {
        return v.to_string();
    }
    String::from_utf8_lossy(&buf).replace('\n', &format!("\n{indent}"))
}

/// The spans of a container's children: (start, end).
fn children(node: &Node) -> Vec<(usize, usize)> {
    match node {
        Node::Object { members, .. } => members.iter().map(|m| (m.key_start, m.value.end())).collect(),
        Node::Array { items, .. } => items.iter().map(|i| (i.start(), i.end())).collect(),
        Node::Scalar { .. } => Vec::new(),
    }
}

impl JsonDoc {
    /// Parses a text that must hold one object; an absent file is an empty one.
    pub fn parse(text: Option<&str>) -> Result<JsonDoc, JsonEditError> {
        let text = text.unwrap_or("{}\n");
        let text = if text.trim().is_empty() { "{}\n" } else { text };
        match parse(text)? {
            Node::Object { .. } => Ok(JsonDoc { text: text.to_owned() }),
            _ => Err(JsonEditError::Shape("it is not a JSON object".to_owned())),
        }
    }

    /// The text.
    pub fn text(&self) -> &str {
        &self.text
    }

    fn tree(&self) -> Result<Node, JsonEditError> {
        parse(&self.text)
    }

    /// The value at a path.
    pub fn get(&self, key: &Segments) -> Option<Value> {
        let tree = self.tree().ok()?;
        node_at(&tree, key.segments()).map(Node::to_value)
    }

    /// Whether the array at `key` holds `item`.
    pub fn has_item(&self, key: &Segments, item: &Value) -> bool {
        matches!(self.get(key), Some(Value::Array(a)) if a.contains(item))
    }

    /// Whether the object has no member.
    pub fn is_empty(&self) -> bool {
        matches!(self.tree(), Ok(Node::Object { members, .. }) if members.is_empty())
    }

    /// Inserts `child` (a member text or an item text) as the last child of the container at `at`.
    fn insert_child(&mut self, at: &Node, child: impl Fn(&str, &str) -> String) {
        let unit = unit(&self.text);
        let kids = children(at);
        let (open, close) = (at.start(), at.end() - 1);
        match (kids.first(), kids.last()) {
            (Some(&(first, _)), Some(&(_, last_end))) => {
                let multiline = self.text[open..first].contains('\n');
                let ins = if multiline {
                    let indent = line_indent(&self.text, first).to_owned();
                    format!(",\n{indent}{}", child(&unit, &indent))
                } else {
                    format!(", {}", child(&unit, ""))
                };
                self.text.insert_str(last_end, &ins);
            }
            _ => {
                let closing = line_indent(&self.text, open).to_owned();
                let inner = format!("{closing}{unit}");
                let ins = format!("\n{inner}{}\n{closing}", child(&unit, &inner));
                self.text.replace_range(open + 1..close, &ins);
            }
        }
    }

    /// The deepest existing object on `segs` and how many segments it covers.
    fn deepest(&self, segs: &[String]) -> Result<(Node, usize), JsonEditError> {
        let tree = self.tree()?;
        let mut at = tree.clone();
        let mut depth = 0;
        for k in segs {
            match at.get(k) {
                Some(n) => {
                    at = n.clone();
                    depth += 1;
                }
                None => break,
            }
        }
        Ok((at, depth))
    }

    /// Puts `value` at `segs`, building the missing objects: only when the path is absent.
    fn put(&mut self, segs: &[String], value: Value) -> Result<(), JsonEditError> {
        let (at, depth) = self.deepest(segs)?;
        if depth == segs.len() {
            return Ok(());
        }
        if !matches!(at, Node::Object { .. }) {
            return Err(JsonEditError::Shape(format!("{} is not an object", Segments::new(&segs[..depth]))));
        }
        let mut v = value;
        for k in segs[depth + 1..].iter().rev() {
            let mut m = serde_json::Map::new();
            m.insert(k.clone(), v);
            v = Value::Object(m);
        }
        let key = Value::String(segs[depth].clone()).to_string();
        self.insert_child(&at, |unit, indent| format!("{key}: {}", value_text(&v, unit, indent)));
        Ok(())
    }

    /// Appends `item` to the array at `key` (created when absent), unless it holds it (10.15).
    pub fn append(&mut self, key: &Segments, item: &Value) -> Result<(), JsonEditError> {
        let segs = key.segments();
        let tree = self.tree()?;
        match node_at(&tree, segs) {
            None => self.put(segs, Value::Array(vec![item.clone()])),
            Some(n @ Node::Array { items, .. }) => {
                if items.iter().any(|i| i.to_value() == *item) {
                    return Ok(());
                }
                let n = n.clone();
                self.insert_child(&n, |unit, indent| value_text(item, unit, indent));
                Ok(())
            }
            Some(_) => Err(JsonEditError::Shape(format!("{key} is not an array"))),
        }
    }

    /// Puts `item` first in the array at `key` (created when absent), unless it holds it.
    pub fn prepend(&mut self, key: &Segments, item: &Value) -> Result<(), JsonEditError> {
        let tree = self.tree()?;
        let Some(Node::Array { items, .. }) = node_at(&tree, key.segments()) else {
            return self.append(key, item);
        };
        let Some(first) = items.first().map(Node::start).filter(|_| !self.has_item(key, item)) else {
            return self.append(key, item);
        };
        let start = self.text[..first].rfind('\n').map_or(0, |i| i + 1);
        let own_line = self.text[start..first].trim().is_empty();
        let indent = if own_line { &self.text[start..first] } else { "" };
        let after = if own_line { format!(",\n{indent}") } else { ", ".to_owned() };
        let ins = format!("{}{after}", value_text(item, &unit(&self.text), indent));
        self.text.insert_str(first, &ins);
        Ok(())
    }

    /// Sets `value` at `key` when the path is absent (10.15).
    pub fn set_absent(&mut self, key: &Segments, value: &Value) -> Result<(), JsonEditError> {
        self.put(key.segments(), value.clone())
    }

    /// Sets `value` at `key`: the value there replaced in place, or the path built when absent.
    pub fn set(&mut self, key: &Segments, value: &Value) -> Result<(), JsonEditError> {
        let tree = self.tree()?;
        let Some(at) = node_at(&tree, key.segments()) else {
            return self.put(key.segments(), value.clone());
        };
        if at.to_value() != *value {
            let indent = line_indent(&self.text, at.start()).to_owned();
            let text = value_text(value, &unit(&self.text), &indent);
            self.text.replace_range(at.start()..at.end(), &text);
        }
        Ok(())
    }

    /// Removes the child at `index` of the container at `segs`.
    fn remove_child(&mut self, segs: &[String], index: usize) -> Result<(), JsonEditError> {
        let tree = self.tree()?;
        let Some(at) = node_at(&tree, segs) else {
            return Ok(());
        };
        let kids = children(at);
        let Some(&(start, end)) = kids.get(index) else {
            return Ok(());
        };
        if kids.len() == 1 {
            self.text.replace_range(at.start() + 1..at.end() - 1, "");
            return Ok(());
        }
        if index == 0 {
            self.text.replace_range(start..kids[1].0, "");
            return Ok(());
        }
        let mut cut_end = end;
        if index == kids.len() - 1 {
            let rest = &self.text[end..];
            let ws = rest.len() - rest.trim_start().len();
            if rest[ws..].starts_with(',') {
                cut_end = end + ws + 1;
            }
        }
        self.text.replace_range(kids[index - 1].1..cut_end, "");
        Ok(())
    }

    /// Removes the containers on `segs` left empty, deepest first, never the document itself (10.19).
    fn prune(&mut self, segs: &[String]) -> Result<(), JsonEditError> {
        for depth in (1..=segs.len()).rev() {
            let tree = self.tree()?;
            let empty = match node_at(&tree, &segs[..depth]) {
                Some(Node::Object { members, .. }) => members.is_empty(),
                Some(Node::Array { items, .. }) => items.is_empty(),
                _ => false,
            };
            if !empty {
                break;
            }
            let parent = &segs[..depth - 1];
            let index = match node_at(&tree, parent) {
                Some(Node::Object { members, .. }) => members.iter().rposition(|m| m.key == segs[depth - 1]),
                _ => None,
            };
            match index {
                Some(i) => self.remove_child(parent, i)?,
                None => break,
            }
        }
        Ok(())
    }

    /// Removes `item` from the array at `key`, and the containers it leaves empty; whether it was there.
    pub fn remove_item(&mut self, key: &Segments, item: &Value) -> Result<bool, JsonEditError> {
        let key = key.segments();
        let tree = self.tree()?;
        let index = match node_at(&tree, key) {
            Some(Node::Array { items, .. }) => items.iter().position(|i| i.to_value() == *item),
            _ => None,
        };
        let Some(i) = index else { return Ok(false) };
        self.remove_child(key, i)?;
        self.prune(key)?;
        Ok(true)
    }

    /// Removes the member at `key` when it holds `value`, and the containers it leaves empty; whether it was there.
    pub fn remove_value(&mut self, key: &Segments, value: &Value) -> Result<bool, JsonEditError> {
        let Some((last, parent)) = key.segments().split_last() else {
            return Ok(false);
        };
        let tree = self.tree()?;
        let index = match node_at(&tree, parent) {
            Some(Node::Object { members, .. }) => {
                members.iter().rposition(|m| m.key == *last && m.value.to_value() == *value)
            }
            _ => None,
        };
        let Some(i) = index else { return Ok(false) };
        self.remove_child(parent, i)?;
        self.prune(parent)?;
        Ok(true)
    }

    /// Makes a one-string list at `key` that string, in place; whether it did.
    pub fn collapse(&mut self, key: &Segments) -> bool {
        let Ok(tree) = self.tree() else { return false };
        let Some(Node::Array { start, end, items }) = node_at(&tree, key.segments()) else {
            return false;
        };
        let [Node::Scalar { value: Value::String(s), .. }] = items.as_slice() else {
            return false;
        };
        let text = Value::String(s.clone()).to_string();
        self.text.replace_range(*start..*end, &text);
        true
    }
}

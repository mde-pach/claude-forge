//! YAML read into JSON values, by one reader in two modes.
//!
//! Strict (pack files, data formats): one document of plain data. Refused: anchors, aliases, tags, several
//! documents, collection keys and duplicate keys; each problem carries its line, so a pack author is pointed at it.
//! Lenient (the project's own files, as people write them): several documents, aliases resolved to their anchor's
//! value, tags ignored, a repeated key's last value kept. Plain scalars resolve with the YAML 1.2 core schema
//! (`null`, `true`, numbers, `0o`/`0x`, `.inf`/`.nan` as null since JSON has none); quoted scalars are strings.

use std::ops::Range;

use saphyr_parser::{Event, Parser, ScalarStyle};
use serde_json::{Map, Value};

use crate::number::float;

/// One reason a text is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum YamlProblem {
    /// Not YAML at all.
    #[error("{message} at line {line}, column {column}")]
    Syntax {
        /// The parser's message.
        message: String,
        /// The line (from 1).
        line: usize,
        /// The column (from 1).
        column: usize,
    },
    /// More than one document.
    #[error("more than one document (line {line})")]
    MultipleDocuments {
        /// Where the second starts.
        line: usize,
    },
    /// An alias (`*name`).
    #[error("aliases are not allowed (line {line})")]
    Alias {
        /// Where.
        line: usize,
    },
    /// An anchor (`&name`).
    #[error("anchors are not allowed (line {line})")]
    Anchor {
        /// Where.
        line: usize,
    },
    /// A tag (`!!str`, `!custom`).
    #[error("tag {tag} is not allowed (line {line})")]
    Tag {
        /// The tag.
        tag: String,
        /// Where.
        line: usize,
    },
    /// A sequence or mapping used as a key.
    #[error("collection keys are not allowed (line {line})")]
    CollectionKey {
        /// Where.
        line: usize,
    },
    /// A key repeated in one mapping.
    #[error("duplicate key {key:?} (line {line})")]
    DuplicateKey {
        /// The key.
        key: String,
        /// Where its repetition is.
        line: usize,
    },
}

/// A text refused, with every problem found.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))]
pub struct YamlError {
    /// The problems, in text order.
    pub problems: Vec<YamlProblem>,
}

enum Frame {
    Seq(Vec<Value>),
    Map { map: Map<String, Value>, key: Option<String>, typed_keys: Vec<Value> },
}

struct Builder {
    stack: Vec<Frame>,
    /// The documents read, and how many have started.
    docs: Vec<Value>,
    documents: usize,
    problems: Vec<YamlProblem>,
    /// Lenient: aliases, anchors, tags, several documents and repeated keys are read, not refused.
    lenient: bool,
    /// The anchors met (lenient), by id, and the anchor of each open collection.
    anchors: std::collections::HashMap<usize, Value>,
    open: Vec<usize>,
}

/// Parses `text` strictly, as JSON (`null` for an empty text).
pub fn parse_strict(text: &str) -> Result<Value, YamlError> {
    parse(text, false).map(|docs| docs.into_iter().next().unwrap_or(Value::Null))
}

/// The documents of a text as people write YAML, as JSON: aliases resolved, tags ignored, a repeated key's last
/// value kept.
pub fn parse_lenient(text: &str) -> Result<Vec<Value>, YamlError> {
    parse(text, true)
}

/// A node of a text's document, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Its bytes: from its first key, dash, bracket or character to the end of its content, comments and line breaks
    /// after it left out. Empty for a value that is not written (`key:`), right after the key's colon.
    pub at: Range<usize>,
    /// Whether it is written between brackets (`[a, b]`, `{a: b}`).
    pub flow: bool,
    /// What it is.
    pub kind: Kind,
}

/// What a [`Node`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A scalar, or an alias.
    Scalar,
    /// A list's items.
    List(Vec<Node>),
    /// A mapping's entries.
    Map(Vec<Member>),
}

/// An entry of a mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its key, unquoted.
    pub key: String,
    /// Its bytes, from its key to the end of its value.
    pub at: Range<usize>,
    /// Its value.
    pub value: Node,
}

/// Where the content of `text`'s one document is, located by the parser: an empty scalar for a text without any;
/// `None` when it is not YAML, holds several documents, or uses a collection as a key.
pub fn locate(text: &str) -> Option<Node> {
    // the parser counts characters
    let offsets: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    let byte = |index: usize| offsets.get(index).copied().unwrap_or(text.len());
    let mut open: Vec<Open> = Vec::new();
    let mut root = None;
    for item in Parser::new_from_str(text) {
        let (event, span) = item.ok()?;
        let (start, end) = (byte(span.start.index()), byte(span.end.index()));
        let node = match event {
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                let map = matches!(event, Event::MappingStart(..));
                let flow = text[start..].starts_with(['[', '{']);
                open.push(Open { start, flow, map, key: None, items: Vec::new(), members: Vec::new() });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let done = open.pop()?;
                let last = done.items.last().map(|n| n.at.end).or(done.members.last().map(|m| m.at.end));
                // the parser's span of a closing bracket takes in the comment after it
                let end = if done.flow { start + 1 } else { last.unwrap_or(done.start) };
                // a block mapping starts at its first key, a block list at its first dash, whatever precedes them (a
                // tag, an anchor)
                let start = match open.last().and_then(|o| o.key.as_ref()) {
                    _ if done.flow => done.start,
                    _ if done.map => done.members.first().map_or(done.start, |m| m.at.start),
                    Some((_, key)) => first_dash(text, key.end).unwrap_or(done.start),
                    None => done.start,
                };
                let kind = if done.map { Kind::Map(done.members) } else { Kind::List(done.items) };
                Node { at: start..end, flow: done.flow, kind }
            }
            Event::Scalar(value, ..) => {
                let node = scalar(text, start, end);
                match open.last_mut().filter(|o| o.map && o.key.is_none()) {
                    Some(o) => {
                        o.key = Some((value.into_owned(), node.at));
                        continue;
                    }
                    None => node,
                }
            }
            Event::Alias(_) => scalar(text, start, end),
            Event::DocumentStart(_) if root.is_some() => return None,
            _ => continue,
        };
        match open.last_mut() {
            None => root = Some(node),
            Some(o) if !o.map => o.items.push(node),
            Some(o) => {
                let (key, at) = o.key.take()?;
                let colon = at.end + text[at.end..].find(':')? + 1;
                let value = if node.at.is_empty() { Node { at: colon..colon, ..node } } else { node };
                o.members.push(Member { key, at: at.start..value.at.end, value });
            }
        }
    }
    Some(root.unwrap_or(Node { at: 0..0, flow: false, kind: Kind::Scalar }))
}

/// The dash the block list written as the value of the key ending at `key` starts with. The parser gives a list whose
/// dashes stand at its key's column (`repos:` then `- repo: x`) its first item's place.
fn first_dash(text: &str, key: usize) -> Option<usize> {
    let mut at = key + text[key..].find(':')? + 1;
    loop {
        at += text[at..].len() - text[at..].trim_start().len();
        let rest = &text[at..];
        at += match rest.as_bytes().first()? {
            b'-' => return Some(at),
            b'#' => rest.find('\n')?,
            b'&' | b'!' => rest.find(char::is_whitespace)?,
            _ => return None,
        };
    }
}

/// Where the value at `path` starts in `text`: its key, or itself for an item of a list, which its index names; `None`
/// when it is not there or [`locate`] finds no document.
pub fn offset_of(text: &str, path: &[String]) -> Option<usize> {
    let mut at = locate(text)?;
    let mut start = None;
    for segment in path {
        (at, start) = match at.kind {
            Kind::Map(members) => {
                let member = members.into_iter().rev().find(|m| m.key == *segment)?;
                (member.value, Some(member.at.start))
            }
            Kind::List(items) => {
                let item = items.into_iter().nth(segment.parse().ok()?)?;
                let start = item.at.start;
                (item, Some(start))
            }
            Kind::Scalar => return None,
        };
    }
    start
}

/// A scalar's node: to its closing quote, or without the line breaks a block scalar's span takes in.
fn scalar(text: &str, start: usize, end: usize) -> Node {
    let written = &text[start..end.max(start)];
    let len = quoted(written).unwrap_or_else(|| written.trim_end().len());
    Node { at: start..start + len, flow: false, kind: Kind::Scalar }
}

/// The length of the quoted scalar `written` starts with, its quotes included: the parser's span takes in the comment
/// after it.
fn quoted(written: &str) -> Option<usize> {
    let quote = written.bytes().next().filter(|b| matches!(b, b'"' | b'\''))?;
    let mut bytes = written.bytes().enumerate().skip(1).peekable();
    while let Some((i, b)) = bytes.next() {
        let escapes = if quote == b'"' { b == b'\\' } else { b == quote && bytes.peek().is_some_and(|n| n.1 == quote) };
        if escapes {
            bytes.next();
        } else if b == quote {
            return Some(i + 1);
        }
    }
    None
}

/// A collection being read by [`locate`].
struct Open {
    start: usize,
    flow: bool,
    map: bool,
    /// The key read, waiting for its value.
    key: Option<(String, Range<usize>)>,
    items: Vec<Node>,
    members: Vec<Member>,
}

fn parse(text: &str, lenient: bool) -> Result<Vec<Value>, YamlError> {
    let mut b = Builder {
        stack: Vec::new(),
        docs: Vec::new(),
        documents: 0,
        problems: Vec::new(),
        lenient,
        anchors: std::collections::HashMap::new(),
        open: Vec::new(),
    };
    for item in Parser::new_from_str(text) {
        match item {
            Ok((event, span)) => b.event(event, span.start.line()),
            Err(e) => {
                let m = e.marker();
                let syntax = YamlProblem::Syntax { message: e.info().to_owned(), line: m.line(), column: m.col() + 1 };
                b.problems.push(syntax);
                return Err(YamlError { problems: b.problems });
            }
        }
    }
    if b.problems.is_empty() { Ok(b.docs) } else { Err(YamlError { problems: b.problems }) }
}

fn tag_name(tag: &saphyr_parser::Tag) -> String {
    match tag.handle.as_str() {
        "tag:yaml.org,2002:" => format!("!!{}", tag.suffix),
        handle => format!("{handle}{}", tag.suffix),
    }
}

impl Builder {
    fn event(&mut self, event: Event<'_>, line: usize) {
        match event {
            Event::StreamStart | Event::StreamEnd | Event::Nothing | Event::DocumentEnd => {}
            Event::DocumentStart(_) => {
                self.documents += 1;
                if self.documents > 1 {
                    self.refuse(YamlProblem::MultipleDocuments { line });
                }
            }
            Event::Alias(id) => {
                self.refuse(YamlProblem::Alias { line });
                let v = self.anchors.get(&id).cloned().unwrap_or(Value::Null);
                self.attach(v, line);
            }
            Event::Scalar(value, style, anchor, tag) => {
                self.check_anchor_and_tag(anchor, tag.as_deref(), line);
                let typed =
                    if style == ScalarStyle::Plain { resolve_plain(&value) } else { Value::String(value.to_string()) };
                self.anchor(anchor, &typed);
                self.attach(typed, line);
            }
            Event::SequenceStart(anchor, tag) => self.open(anchor, tag.as_deref(), Frame::Seq(Vec::new()), line),
            Event::MappingStart(anchor, tag) => {
                let frame = Frame::Map { map: Map::new(), key: None, typed_keys: Vec::new() };
                self.open(anchor, tag.as_deref(), frame, line);
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let done = match self.stack.pop() {
                    Some(Frame::Seq(items)) => Value::Array(items),
                    Some(Frame::Map { map, .. }) => Value::Object(map),
                    None => Value::Null,
                };
                let anchor = self.open.pop().unwrap_or(0);
                self.anchor(anchor, &done);
                self.attach(done, line);
            }
        }
    }

    /// A problem in a strict read; a lenient one reads on.
    fn refuse(&mut self, problem: YamlProblem) {
        if !self.lenient {
            self.problems.push(problem);
        }
    }

    /// Remembers the value of an anchor (`0` is none).
    fn anchor(&mut self, anchor: usize, value: &Value) {
        if anchor != 0 {
            self.anchors.insert(anchor, value.clone());
        }
    }

    /// Opens a sequence or mapping.
    fn open(&mut self, anchor: usize, tag: Option<&saphyr_parser::Tag>, frame: Frame, line: usize) {
        self.check_anchor_and_tag(anchor, tag, line);
        if matches!(self.stack.last(), Some(Frame::Map { key: None, .. })) {
            self.refuse(YamlProblem::CollectionKey { line });
        }
        self.open.push(anchor);
        self.stack.push(frame);
    }

    fn check_anchor_and_tag(&mut self, anchor: usize, tag: Option<&saphyr_parser::Tag>, line: usize) {
        if anchor != 0 {
            self.refuse(YamlProblem::Anchor { line });
        }
        if let Some(tag) = tag {
            self.refuse(YamlProblem::Tag { tag: tag_name(tag), line });
        }
    }

    /// Places a finished node, as a value or as the key of the next one.
    fn attach(&mut self, node: Value, line: usize) {
        match self.stack.last_mut() {
            None => self.docs.push(node),
            Some(Frame::Seq(items)) => items.push(node),
            Some(Frame::Map { map, key, typed_keys }) => match key.take() {
                Some(k) => {
                    map.insert(k, node);
                }
                None => {
                    let name = match &node {
                        Value::Null => String::new(),
                        Value::String(s) => s.clone(),
                        Value::Array(_) | Value::Object(_) => "?".to_owned(),
                        other => other.to_string(),
                    };
                    let repeated = typed_keys.contains(&node) || map.contains_key(&name);
                    typed_keys.push(node);
                    *key = Some(name.clone());
                    if repeated {
                        self.refuse(YamlProblem::DuplicateKey { key: name, line });
                    }
                }
            },
        }
    }
}

/// A plain scalar under the YAML 1.2 core schema, as JSON.
pub fn resolve_plain(s: &str) -> Value {
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    match s {
        "" | "~" | "null" | "Null" | "NULL" | ".nan" | ".NaN" | ".NAN" => Value::Null,
        _ if matches!(unsigned, ".inf" | ".Inf" | ".INF") => Value::Null,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ => number(s, unsigned).unwrap_or_else(|| Value::String(s.to_owned())),
    }
}

/// A plain scalar that is a core-schema number: `0o` octal, `0x` hex, an integer or a float.
fn number(s: &str, unsigned: &str) -> Option<Value> {
    let in_radix = |prefix: &str, base: u32| {
        let digits = s.strip_prefix(prefix).filter(|d| !d.is_empty() && d.chars().all(|c| c.is_digit(base)))?;
        Some(radix(digits, base))
    };
    if let Some(v) = in_radix("0o", 8).or_else(|| in_radix("0x", 16)) {
        return Some(v);
    }
    if !unsigned.is_empty() && unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return Some(match s.parse::<i64>() {
            Ok(i) => Value::Number(i.into()),
            Err(_) => float(s.parse::<f64>().unwrap_or(f64::NAN)),
        });
    }
    if !is_core_float(unsigned) {
        return None;
    }
    let mut norm = s.to_owned();
    if norm.ends_with('.') {
        norm.push('0');
    }
    let norm = norm.replace("-.", "-0.").replace("+.", "+0.");
    let norm = if norm.starts_with('.') { format!("0{norm}") } else { norm };
    norm.replace(".e", ".0e").replace(".E", ".0E").parse::<f64>().ok().map(float)
}

fn is_core_float(s: &str) -> bool {
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let some_digits = |t: &str| !t.is_empty() && digits(t);
    let (mantissa, exp) = match s.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(e.strip_prefix(['-', '+']).unwrap_or(e))),
        None => (s, None),
    };
    if exp.is_some_and(|e| !some_digits(e)) {
        return false;
    }
    match mantissa.split_once('.') {
        Some(("", frac)) => some_digits(frac),
        Some((int, frac)) => digits(int) && digits(frac),
        None => exp.is_some() && some_digits(mantissa),
    }
}

fn radix(digits: &str, base: u32) -> Value {
    match u64::from_str_radix(digits, base) {
        Ok(u) => Value::Number(u.into()),
        Err(_) => {
            float(digits.chars().fold(0f64, |acc, c| acc * f64::from(base) + f64::from(c.to_digit(base).unwrap_or(0))))
        }
    }
}

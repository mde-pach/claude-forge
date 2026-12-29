//! Where each node of a YAML text is, as the parser locates it: what an edit in place and the line of a value need.

use std::ops::Range;

use saphyr_parser::{Event, Parser};

use crate::tree::{self, Kind};

/// A node of a YAML text, and where it is.
pub type Node = tree::Node<()>;

/// An entry of a YAML mapping.
pub type Member = tree::Member<()>;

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
                open.push(Open::at(text, start, matches!(event, Event::MappingStart(..))));
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let done = open.pop()?;
                done.closed(text, start, open.last().and_then(|o| o.key.as_ref()))
            }
            Event::Scalar(value, ..) => {
                let node = scalar(text, start, end);
                if let Some(map) = open.last_mut().filter(|o| o.map && o.key.is_none()) {
                    map.key = Some((value.into_owned(), node.at));
                    continue;
                }
                node
            }
            Event::Alias(_) => scalar(text, start, end),
            Event::DocumentStart(_) if root.is_some() => return None,
            _ => continue,
        };
        match open.last_mut() {
            None => root = Some(node),
            Some(holder) => holder.take(text, node)?,
        }
    }
    Some(root.unwrap_or(Node { at: 0..0, flow: false, kind: Kind::Scalar(()) }))
}

/// Where the value at `path` starts in `text`: its key, or itself for an item of a list, which its index names; `None`
/// when it is not there or [`locate`] finds no document.
pub fn offset_of(text: &str, path: &[String]) -> Option<usize> {
    locate(text)?.place(path)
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

impl Open {
    /// The mapping (`map`) or list that starts at `start`.
    fn at(text: &str, start: usize, map: bool) -> Open {
        let flow = text[start..].starts_with(['[', '{']);
        Open { start, flow, map, key: None, items: Vec::new(), members: Vec::new() }
    }

    /// Takes the next node of it: an item, or the value of the key read; `None` when no key was read, the node being one.
    fn take(&mut self, text: &str, node: Node) -> Option<()> {
        if !self.map {
            self.items.push(node);
            return Some(());
        }
        let (key, at) = self.key.take()?;
        let colon = at.end + text[at.end..].find(':')? + 1;
        let value = if node.at.is_empty() { Node { at: colon..colon, ..node } } else { node };
        self.members.push(Member { key, at: at.start..value.at.end, value });
        Some(())
    }

    /// Its node, now that the parser ends it at `end`; `key`: the key it is the value of.
    fn closed(self, text: &str, end: usize, key: Option<&(String, Range<usize>)>) -> Node {
        let at = if self.flow {
            // the parser's span of a closing bracket takes in the comment after it
            self.start..end + 1
        } else {
            // a block mapping starts at its first key, a block list at its first dash, whatever precedes them (a tag, an
            // anchor)
            let first = match key {
                _ if self.map => self.members.first().map(|m| m.at.start),
                Some((_, key)) => first_dash(text, key.end),
                None => None,
            };
            let last = self.items.last().map(|n| n.at.end).or(self.members.last().map(|m| m.at.end));
            first.unwrap_or(self.start)..last.unwrap_or(self.start)
        };
        let kind = if self.map { Kind::Map(self.members) } else { Kind::List(self.items) };
        Node { at, flow: self.flow, kind }
    }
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

/// A scalar's node: to its closing quote, or without the line breaks a block scalar's span takes in.
fn scalar(text: &str, start: usize, end: usize) -> Node {
    let written = &text[start..end.max(start)];
    let len = quoted(written).unwrap_or_else(|| written.trim_end().len());
    Node { at: start..start + len, flow: false, kind: Kind::Scalar(()) }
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

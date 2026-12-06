//! JSON with comments and trailing commas (`tsconfig.json`, `.vscode/settings.json`, Claude Code's settings), read by
//! one positional parser: comments and commas are skipped by position, so text inside strings (`"a//b"`, `",}"`) is
//! never touched. Every node keeps its byte span, so an editor can change one value and leave the rest as written.

use serde_json::{Map, Value};

/// A parsed node with its byte span in the source.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// `{…}`, members in source order (duplicates kept; the last one wins in [`Node::to_value`] and [`Node::get`]).
    Object {
        /// Offset of `{`.
        start: usize,
        /// Offset just after `}`.
        end: usize,
        /// The members.
        members: Vec<Member>,
    },
    /// `[…]`.
    Array {
        /// Offset of `[`.
        start: usize,
        /// Offset just after `]`.
        end: usize,
        /// The items.
        items: Vec<Node>,
    },
    /// A string, number, boolean or null.
    Scalar {
        /// Offset of its first byte.
        start: usize,
        /// Offset just after its last byte.
        end: usize,
        /// Its value.
        value: Value,
    },
}

/// One `"key": value` of an object.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// The key, unescaped.
    pub key: String,
    /// Offset of the key's opening quote.
    pub key_start: usize,
    /// The value.
    pub value: Node,
}

impl Node {
    /// Offset of the node's first byte.
    pub fn start(&self) -> usize {
        match self {
            Node::Object { start, .. } | Node::Array { start, .. } | Node::Scalar { start, .. } => *start,
        }
    }

    /// Offset just after the node's last byte.
    pub fn end(&self) -> usize {
        match self {
            Node::Object { end, .. } | Node::Array { end, .. } | Node::Scalar { end, .. } => *end,
        }
    }

    /// The node as a JSON value.
    pub fn to_value(&self) -> Value {
        match self {
            Node::Object { members, .. } => {
                let mut m = Map::new();
                for mem in members {
                    m.insert(mem.key.clone(), mem.value.to_value());
                }
                Value::Object(m)
            }
            Node::Array { items, .. } => Value::Array(items.iter().map(Node::to_value).collect()),
            Node::Scalar { value, .. } => value.clone(),
        }
    }

    /// An object's member value (the last of that key); `None` for a missing key or a non-object.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Object { members, .. } => members.iter().rev().find(|m| m.key == key).map(|m| &m.value),
            _ => None,
        }
    }
}

/// What is wrong at a [`JsoncError`]'s offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsoncProblem {
    /// Text follows the top-level value.
    TrailingText,
    /// Nesting deeper than 256 levels.
    TooDeep,
    /// `:` missing after a key.
    ExpectedColon,
    /// Neither `,` nor `}` after a member.
    ExpectedCommaOrBrace,
    /// Neither a key nor `}` in an object.
    ExpectedKey,
    /// Neither `,` nor `]` after an item.
    ExpectedCommaOrBracket,
    /// A token that is not a JSON value.
    InvalidValue,
    /// A string with an invalid escape or control character.
    InvalidString,
    /// A string not closed on its line.
    UnterminatedString,
    /// The text ends inside a value.
    UnexpectedEnd,
}

impl std::fmt::Display for JsoncProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            JsoncProblem::TrailingText => "unexpected text after the value",
            JsoncProblem::TooDeep => "nested too deeply",
            JsoncProblem::ExpectedColon => "expected ':'",
            JsoncProblem::ExpectedCommaOrBrace => "expected ',' or '}'",
            JsoncProblem::ExpectedKey => "expected a key or '}'",
            JsoncProblem::ExpectedCommaOrBracket => "expected ',' or ']'",
            JsoncProblem::InvalidValue => "invalid value",
            JsoncProblem::InvalidString => "invalid string",
            JsoncProblem::UnterminatedString => "unterminated string",
            JsoncProblem::UnexpectedEnd => "unexpected end of text",
        })
    }
}

/// A text that is not JSONC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{problem} at byte {offset}")]
pub struct JsoncError {
    /// The byte offset of the problem.
    pub offset: usize,
    /// The problem.
    pub problem: JsoncProblem,
}

/// Parses `text` into a tree with spans.
pub fn parse_tree(text: &str) -> Result<Node, JsoncError> {
    let mut p = Parser { b: text.as_bytes(), s: text, i: 0 };
    p.skip();
    let node = p.value(0)?;
    p.skip();
    if p.i != p.b.len() {
        return Err(p.err(JsoncProblem::TrailingText));
    }
    Ok(node)
}

/// Parses `text` into a JSON value.
pub fn parse(text: &str) -> Result<Value, JsoncError> {
    parse_tree(text).map(|n| n.to_value())
}

const MAX_DEPTH: usize = 256;

struct Parser<'a> {
    b: &'a [u8],
    s: &'a str,
    i: usize,
}

impl Parser<'_> {
    fn err(&self, problem: JsoncProblem) -> JsoncError {
        JsoncError { offset: self.i, problem }
    }

    fn rest(&self) -> &[u8] {
        self.b.get(self.i..).unwrap_or_default()
    }

    /// Skips blanks, comments and a byte-order mark.
    fn skip(&mut self) {
        loop {
            while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            }
            if self.rest().starts_with(b"//") {
                while self.i < self.b.len() && self.b[self.i] != b'\n' {
                    self.i += 1;
                }
            } else if self.rest().starts_with(b"/*") {
                match self.s[self.i + 2..].find("*/") {
                    Some(k) => self.i += k + 4,
                    None => self.i = self.b.len(),
                }
            } else if self.rest().starts_with(b"\xEF\xBB\xBF") {
                self.i += 3;
            } else {
                return;
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Node, JsoncError> {
        if depth > MAX_DEPTH {
            return Err(self.err(JsoncProblem::TooDeep));
        }
        let start = self.i;
        match self.b.get(self.i) {
            Some(b'{') => self.object(start, depth),
            Some(b'[') => self.array(start, depth),
            Some(b'"') => {
                let value = Value::String(self.string()?);
                Ok(Node::Scalar { start, end: self.i, value })
            }
            Some(_) => self.scalar(start),
            None => Err(self.err(JsoncProblem::UnexpectedEnd)),
        }
    }

    fn object(&mut self, start: usize, depth: usize) -> Result<Node, JsoncError> {
        self.i += 1;
        let mut members = Vec::new();
        loop {
            self.skip();
            match self.b.get(self.i) {
                Some(b'}') => {
                    self.i += 1;
                    break;
                }
                Some(b'"') => {
                    let key_start = self.i;
                    let key = self.string()?;
                    self.skip();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err(self.err(JsoncProblem::ExpectedColon));
                    }
                    self.i += 1;
                    self.skip();
                    let value = self.value(depth + 1)?;
                    members.push(Member { key, key_start, value });
                    self.skip();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {}
                        _ => return Err(self.err(JsoncProblem::ExpectedCommaOrBrace)),
                    }
                }
                _ => return Err(self.err(JsoncProblem::ExpectedKey)),
            }
        }
        Ok(Node::Object { start, end: self.i, members })
    }

    fn array(&mut self, start: usize, depth: usize) -> Result<Node, JsoncError> {
        self.i += 1;
        let mut items = Vec::new();
        loop {
            self.skip();
            if self.b.get(self.i) == Some(&b']') {
                self.i += 1;
                break;
            }
            items.push(self.value(depth + 1)?);
            self.skip();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => {}
                _ => return Err(self.err(JsoncProblem::ExpectedCommaOrBracket)),
            }
        }
        Ok(Node::Array { start, end: self.i, items })
    }

    /// A number, `true`, `false` or `null`: the token up to a delimiter, read as JSON.
    fn scalar(&mut self, start: usize) -> Result<Node, JsoncError> {
        while self.i < self.b.len()
            && !matches!(self.b[self.i], b',' | b']' | b'}' | b' ' | b'\t' | b'\n' | b'\r' | b'/')
        {
            self.i += 1;
        }
        let invalid = JsoncError { offset: start, problem: JsoncProblem::InvalidValue };
        let value: Value = serde_json::from_str(&self.s[start..self.i]).map_err(|_| invalid)?;
        if value.is_object() || value.is_array() || value.is_string() {
            return Err(invalid);
        }
        Ok(Node::Scalar { start, end: self.i, value })
    }

    /// A string starting at the current `"`, unescaped as JSON does.
    fn string(&mut self) -> Result<String, JsoncError> {
        let start = self.i;
        self.i += 1;
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    return serde_json::from_str(&self.s[start..self.i])
                        .map_err(|_| JsoncError { offset: start, problem: JsoncProblem::InvalidString });
                }
                b'\n' => break,
                _ => self.i += 1,
            }
        }
        Err(JsoncError { offset: start, problem: JsoncProblem::UnterminatedString })
    }
}

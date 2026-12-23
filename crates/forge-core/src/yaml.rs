//! YAML read into JSON values, by one reader in two modes.
//!
//! Strict (pack files, data formats): one document of plain data. Refused: anchors, aliases, tags, several
//! documents, collection keys and duplicate keys; each problem carries its line, so a pack author is pointed at it.
//! Lenient (the project's own files, as people write them): several documents, aliases resolved to their anchor's
//! value, tags ignored, a repeated key's last value kept. Plain scalars resolve with the YAML 1.2 core schema
//! (`null`, `true`, numbers, `0o`/`0x`, `.inf`/`.nan` as null since JSON has none); quoted scalars are strings.

use saphyr_parser::{Event, Parser, ScalarStyle};
use serde_json::{Map, Number, Value};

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

/// Where one item of a block list sits in the text: its first and last lines (from 0), and the column of its first
/// key when it is a mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    /// The line its content starts on.
    pub first: usize,
    /// The last line holding its content.
    pub last: usize,
    /// The column of its first key, when it is a mapping.
    pub column: Option<usize>,
}

/// The items of the list at the top-level key `key`, in order, located by the parser (nested lists, comments and
/// block scalars inside an item are the item's); `None` when the text is not YAML or `key` holds no list.
pub fn top_list_items(text: &str, key: &str) -> Option<Vec<ListItem>> {
    let mut depth = 0usize;
    // at depth 1 (the top mapping), whether the next scalar is a key, and whether the last key was `key`
    let (mut at_key, mut wanted) = (true, false);
    let mut in_list = false;
    let mut items: Vec<ListItem> = Vec::new();
    for item in Parser::new_from_str(text) {
        let (event, span) = item.ok()?;
        let (start, end) = (span.start.line().saturating_sub(1), span.end.line().saturating_sub(1));
        // a block scalar ends at the start of the line after its content
        let end = if span.end.col() == 0 && end > start { end - 1 } else { end };
        let opens = matches!(event, Event::SequenceStart(..) | Event::MappingStart(..));
        let closes = matches!(event, Event::SequenceEnd | Event::MappingEnd);
        if in_list {
            if closes && depth == 2 {
                return Some(items);
            }
            if depth == 2 && (opens || matches!(event, Event::Scalar(..) | Event::Alias(_))) {
                let column = matches!(event, Event::MappingStart(..)).then(|| span.start.col());
                items.push(ListItem { first: start, last: end.max(start), column });
            } else if let Some(it) = items.last_mut().filter(|_| !closes) {
                it.last = it.last.max(end);
            }
        } else if depth == 1 && matches!(event, Event::SequenceStart(..)) && wanted {
            in_list = true;
        } else if depth == 1 && !closes {
            match &event {
                Event::Scalar(v, ..) if at_key => {
                    wanted = v == key;
                    at_key = false;
                }
                // a value: the next scalar here is a key
                _ => at_key = true,
            }
        }
        if opens {
            depth += 1;
        } else if closes {
            depth = depth.saturating_sub(1);
        }
    }
    None
}

/// A collection being read for [`line_of`]: how many segments of the path lead to it (`None`: it is off the path).
struct OnPath {
    depth: Option<usize>,
    /// In a mapping, the key whose value comes next.
    key: Option<String>,
    /// In a list, the index of the next item.
    index: Option<usize>,
}

/// The line (from 1) of the value at `path` in `text`, one YAML document: its key's, or its own for an item of a list,
/// which its index names; `None` when it is not there or the text does not parse.
pub fn line_of(text: &str, path: &[String]) -> Option<u32> {
    let mut open: Vec<OnPath> = Vec::new();
    for item in Parser::new_from_str(text) {
        let (event, span) = item.ok()?;
        let opens = match &event {
            Event::MappingStart(..) => Some(None),
            Event::SequenceStart(..) => Some(Some(0)),
            Event::Scalar(..) | Event::Alias(_) => None,
            Event::MappingEnd | Event::SequenceEnd => {
                open.pop();
                continue;
            }
            _ => continue,
        };
        // how much of the path leads to this node: its parent's part, then its key or index
        let depth = match open.last_mut() {
            None => Some(0),
            Some(parent) => {
                let on = |name: &str| parent.depth.filter(|d| path.get(*d).is_some_and(|s| s == name)).map(|d| d + 1);
                let (reached, named) = match (parent.index, parent.key.take()) {
                    (Some(i), _) => {
                        let reached = on(&i.to_string());
                        parent.index = Some(i + 1);
                        (reached, true)
                    }
                    (None, Some(key)) => (on(&key), false),
                    (None, None) => {
                        let key = if let Event::Scalar(v, ..) = &event { v.to_string() } else { String::new() };
                        let reached = on(&key);
                        parent.key = Some(key);
                        (reached, true)
                    }
                };
                if named && reached == Some(path.len()) {
                    return u32::try_from(span.start.line()).ok();
                }
                reached
            }
        };
        if let Some(index) = opens {
            open.push(OnPath { depth, key: None, index });
        }
    }
    None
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

/// A float as JSON: a whole number within the safe integer range as an integer, a non-finite one as null.
fn float(f: f64) -> Value {
    const SAFE: f64 = 9_007_199_254_740_992.0;
    if !f.is_finite() {
        return Value::Null;
    }
    if f.fract() == 0.0 && f.abs() <= SAFE {
        return Value::Number((f as i64).into());
    }
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

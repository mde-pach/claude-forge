//! Strict YAML: one document of plain data, read into JSON values with every scalar's position.
//!
//! Refused: anchors, aliases, tags, several documents, collection keys and duplicate keys. Plain scalars resolve
//! with the YAML 1.2 core schema (`null`, `true`, numbers, `0o`/`0x`, `.inf`/`.nan` as null since JSON has none);
//! quoted scalars are strings. Each problem carries its line, so a pack author is pointed at it.

use saphyr_parser::{Event, Parser, ScalarStyle, Span};
use serde_json::{Map, Number, Value};

/// A YAML text parsed strictly.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// The document as JSON (`null` for an empty text).
    pub value: Value,
    /// Every scalar value (not key), with its JSON pointer and position.
    pub scalars: Vec<Scalar>,
}

/// Whether a scalar was written plain or quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Plain: resolved by the core schema.
    Plain,
    /// Quoted, literal or folded: always a string.
    Quoted,
}

/// One scalar value of the document.
#[derive(Debug, Clone, PartialEq)]
pub struct Scalar {
    /// Its JSON pointer (`/rules/0/name`).
    pub pointer: String,
    /// How it was written.
    pub style: Style,
    /// Its text as written (after unquoting).
    pub text: String,
    /// The line it starts on (from 1).
    pub line: usize,
    /// The line it ends on (from 1).
    pub end_line: usize,
    /// The column it ends at (from 0).
    pub end_col: usize,
}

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
    Seq { items: Vec<Value>, pointer: String },
    Map { map: Map<String, Value>, key: Option<String>, typed_keys: Vec<Value>, pointer: String },
}

struct Builder {
    stack: Vec<Frame>,
    root: Option<Value>,
    problems: Vec<YamlProblem>,
}

/// Parses `text` strictly.
pub fn parse_strict(text: &str) -> Result<Parsed, YamlError> {
    let mut b = Builder { stack: Vec::new(), root: None, problems: Vec::new() };
    let mut scalars = Vec::new();
    let mut documents = 0usize;
    for item in Parser::new_from_str(text) {
        let (event, span) = match item {
            Ok(e) => e,
            Err(e) => {
                let m = e.marker();
                b.problems.push(YamlProblem::Syntax {
                    message: e.info().to_owned(),
                    line: m.line(),
                    column: m.col() + 1,
                });
                return Err(YamlError { problems: b.problems });
            }
        };
        let line = span.start.line();
        match event {
            Event::StreamStart | Event::StreamEnd | Event::DocumentEnd | Event::Nothing => {}
            Event::DocumentStart(_) => {
                documents += 1;
                if documents > 1 {
                    b.problems.push(YamlProblem::MultipleDocuments { line });
                }
            }
            Event::Alias(_) => {
                b.problems.push(YamlProblem::Alias { line });
                b.attach(Value::Null, line);
            }
            Event::Scalar(value, style, anchor, tag) => {
                b.check_anchor_and_tag(anchor, tag.as_deref(), line);
                let (typed, style) = if style == ScalarStyle::Plain {
                    (resolve_plain(&value), Style::Plain)
                } else {
                    (Value::String(value.to_string()), Style::Quoted)
                };
                if let Some(pointer) = b.attach(typed, line) {
                    scalars.push(Scalar {
                        pointer,
                        style,
                        text: value.to_string(),
                        line,
                        end_line: span.end.line(),
                        end_col: span.end.col(),
                    });
                }
            }
            Event::SequenceStart(anchor, ref tag) | Event::MappingStart(anchor, ref tag) => {
                b.check_anchor_and_tag(anchor, tag.as_deref(), line);
                let pointer = b.child_pointer(span);
                b.stack.push(if matches!(event, Event::SequenceStart(..)) {
                    Frame::Seq { items: Vec::new(), pointer }
                } else {
                    Frame::Map { map: Map::new(), key: None, typed_keys: Vec::new(), pointer }
                });
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let done = match b.stack.pop() {
                    Some(Frame::Seq { items, .. }) => Value::Array(items),
                    Some(Frame::Map { map, .. }) => Value::Object(map),
                    None => Value::Null,
                };
                b.attach(done, line);
            }
        }
    }
    if b.problems.is_empty() {
        Ok(Parsed { value: b.root.unwrap_or(Value::Null), scalars })
    } else {
        Err(YamlError { problems: b.problems })
    }
}

fn tag_name(tag: &saphyr_parser::Tag) -> String {
    match tag.handle.as_str() {
        "tag:yaml.org,2002:" => format!("!!{}", tag.suffix),
        handle => format!("{handle}{}", tag.suffix),
    }
}

fn escape_pointer(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

impl Builder {
    fn check_anchor_and_tag(&mut self, anchor: usize, tag: Option<&saphyr_parser::Tag>, line: usize) {
        if anchor != 0 {
            self.problems.push(YamlProblem::Anchor { line });
        }
        if let Some(tag) = tag {
            self.problems.push(YamlProblem::Tag { tag: tag_name(tag), line });
        }
    }

    fn child_pointer(&mut self, span: Span) -> String {
        match self.stack.last() {
            None => String::new(),
            Some(Frame::Seq { items, pointer }) => format!("{pointer}/{}", items.len()),
            Some(Frame::Map { key: Some(k), pointer, .. }) => format!("{pointer}/{}", escape_pointer(k)),
            Some(Frame::Map { key: None, pointer, .. }) => {
                let pointer = format!("{pointer}/?");
                self.problems.push(YamlProblem::CollectionKey { line: span.start.line() });
                pointer
            }
        }
    }

    /// Places a finished node; returns its pointer when it is a value (not a key).
    fn attach(&mut self, node: Value, line: usize) -> Option<String> {
        match self.stack.last_mut() {
            None => {
                self.root = Some(node);
                Some(String::new())
            }
            Some(Frame::Seq { items, pointer }) => {
                let at = format!("{pointer}/{}", items.len());
                items.push(node);
                Some(at)
            }
            Some(Frame::Map { map, key, typed_keys, pointer }) => match key.take() {
                Some(k) => {
                    let at = format!("{pointer}/{}", escape_pointer(&k));
                    map.insert(k, node);
                    Some(at)
                }
                None => {
                    let name = match &node {
                        Value::Null => String::new(),
                        Value::String(s) => s.clone(),
                        Value::Bool(b) => b.to_string(),
                        Value::Number(n) => n.to_string(),
                        Value::Array(_) | Value::Object(_) => "?".to_owned(),
                    };
                    if typed_keys.contains(&node) || map.contains_key(&name) {
                        self.problems.push(YamlProblem::DuplicateKey { key: name.clone(), line });
                    }
                    typed_keys.push(node);
                    *key = Some(name);
                    None
                }
            },
        }
    }
}

/// A plain scalar under the YAML 1.2 core schema, as JSON.
pub fn resolve_plain(s: &str) -> Value {
    match s {
        "" | "~" | "null" | "Null" | "NULL" => return Value::Null,
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        ".nan" | ".NaN" | ".NAN" => return Value::Null,
        _ => {}
    }
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    if matches!(unsigned, ".inf" | ".Inf" | ".INF") {
        return Value::Null;
    }
    if let Some(oct) = s.strip_prefix("0o")
        && !oct.is_empty()
        && oct.bytes().all(|b| (b'0'..=b'7').contains(&b))
    {
        return radix(oct, 8);
    }
    if let Some(hex) = s.strip_prefix("0x")
        && !hex.is_empty()
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return radix(hex, 16);
    }
    if !unsigned.is_empty() && unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return match s.parse::<i64>() {
            Ok(i) => Value::Number(i.into()),
            Err(_) => float(s.parse::<f64>().unwrap_or(f64::NAN)),
        };
    }
    if is_core_float(unsigned) {
        let mut norm = s.to_owned();
        if norm.ends_with('.') {
            norm.push('0');
        }
        let norm = norm.replace("-.", "-0.").replace("+.", "+0.");
        let norm = if norm.starts_with('.') { format!("0{norm}") } else { norm };
        let norm = norm.replace(".e", ".0e").replace(".E", ".0E");
        if let Ok(f) = norm.parse::<f64>() {
            return float(f);
        }
    }
    Value::String(s.to_owned())
}

fn is_core_float(s: &str) -> bool {
    let (mantissa, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    if let Some(e) = exp {
        let digits = e.strip_prefix(['-', '+']).unwrap_or(e);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    match mantissa.split_once('.') {
        Some(("", frac)) => !frac.is_empty() && digits(frac),
        Some((int, frac)) => digits(int) && digits(frac),
        None => exp.is_some() && !mantissa.is_empty() && digits(mantissa),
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

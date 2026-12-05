//! What the `type-service` code of both packs shares: LSP positions (0-based lines, UTF-16 columns) against byte
//! offsets of UTF-8 text, `file://` URIs, identifiers, and an LSP diagnostic in the SDK's terms.

use std::path::{Path, PathBuf};

use forge_sdk::types::{DiagSeverity, Diagnostic};
use serde_json::{Value, json};

/// An LSP position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Pos {
    /// The line, from 0.
    pub(crate) line: u32,
    /// The UTF-16 column, from 0.
    pub(crate) character: u32,
}

impl Pos {
    /// As LSP writes it.
    pub(crate) fn json(self) -> Value {
        json!({"line": self.line, "character": self.character})
    }

    /// As LSP wrote it.
    pub(crate) fn from_json(v: &Value) -> Option<Pos> {
        Some(Pos {
            line: u32::try_from(v.get("line")?.as_u64()?).ok()?,
            character: u32::try_from(v.get("character")?.as_u64()?).ok()?,
        })
    }
}

/// A declaration's location, as a server answers it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Loc {
    /// Its file's URI.
    pub(crate) uri: String,
    /// Where in it.
    pub(crate) pos: Pos,
}

/// The LSP position of byte offset `index` of `text`.
pub(crate) fn position(text: &str, index: usize) -> Pos {
    let index = floor_char(text, index.min(text.len()));
    let before = &text[..index];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let character: usize = text[start..index].chars().map(char::len_utf16).sum();
    Pos { line: u32::try_from(line).unwrap_or(u32::MAX), character: u32::try_from(character).unwrap_or(u32::MAX) }
}

/// The byte offset of an LSP position in `text` (clamped to its line).
pub(crate) fn index_of(text: &str, pos: Pos) -> usize {
    let mut i = 0;
    for _ in 0..pos.line {
        match text[i..].find('\n') {
            Some(n) => i += n + 1,
            None => return text.len(),
        }
    }
    let mut col = 0;
    for (j, c) in text[i..].char_indices() {
        if col >= pos.character as usize || c == '\n' {
            return i + j;
        }
        col += c.len_utf16();
    }
    text.len()
}

/// The UTF-16 offset (a JavaScript string index) of byte offset `index`.
pub(crate) fn utf16_index(text: &str, index: usize) -> usize {
    text[..floor_char(text, index.min(text.len()))].chars().map(char::len_utf16).sum()
}

/// The character boundary at or before `i`.
pub(crate) fn floor_char(text: &str, mut i: usize) -> usize {
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The `file://` URI of a path (its real path when it exists), as the language client writes it.
pub(crate) fn uri(path: &Path) -> String {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = String::from("file://");
    for b in real.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The path of a `file://` URI.
pub(crate) fn path_of(uri: &str) -> PathBuf {
    let Some(rest) = uri.strip_prefix("file://") else {
        return PathBuf::from(uri);
    };
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

/// Whether `a` and `b` are the same file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

/// A file's text, lossily.
pub(crate) fn read_text(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Whether `b` may start an identifier (`$` too when `dollar`).
pub(crate) fn is_word_start(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || (dollar && b == b'$')
}

/// Whether `b` may be inside an identifier.
pub(crate) fn is_word(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || (dollar && b == b'$')
}

/// The identifier starting at `i`, if one does.
pub(crate) fn word_at_index(text: &str, i: usize, dollar: bool) -> Option<&str> {
    let b = text.as_bytes();
    if i >= b.len() || !is_word_start(b[i], dollar) {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() && is_word(b[j], dollar) {
        j += 1;
    }
    Some(&text[i..j])
}

/// The first identifier at or after `i` (start, word).
pub(crate) fn next_word(text: &str, mut i: usize, dollar: bool) -> Option<(usize, &str)> {
    let b = text.as_bytes();
    while i < b.len() {
        if is_word_start(b[i], dollar) && (i == 0 || !is_word(b[i - 1], dollar)) {
            return word_at_index(text, i, dollar).map(|w| (i, w));
        }
        i += 1;
    }
    None
}

/// The trailing identifier of `expr` (start, word).
pub(crate) fn last_word(expr: &str, dollar: bool) -> Option<(usize, &str)> {
    let b = expr.as_bytes();
    let mut s = b.len();
    while s > 0 && is_word(b[s - 1], dollar) {
        s -= 1;
    }
    while s < b.len() && !is_word_start(b[s], dollar) {
        s += 1;
    }
    (s < b.len()).then(|| (s, &expr[s..]))
}

/// A value as a list (`null`: none; one value: itself).
pub(crate) fn as_array(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

/// An LSP diagnostic of the file `path` (repository-relative).
pub(crate) fn diagnostic(path: &str, d: &Value) -> Diagnostic {
    let start = &d["range"]["start"];
    let severity = match d.get("severity").and_then(Value::as_u64) {
        Some(2) => DiagSeverity::Warning,
        Some(3 | 4) => DiagSeverity::Info,
        _ => DiagSeverity::Error,
    };
    let code = match d.get("code") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let message = d.get("message").and_then(Value::as_str).unwrap_or("").split('\n').collect::<Vec<_>>().join(" ");
    let at = |k: &str| u32::try_from(start[k].as_u64().unwrap_or(0)).unwrap_or(u32::MAX).saturating_add(1);
    Diagnostic { path: path.to_owned(), line: at("line"), column: at("character"), severity, code, message }
}

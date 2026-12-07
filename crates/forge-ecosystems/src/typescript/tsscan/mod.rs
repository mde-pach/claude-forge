//! Reading TypeScript declarations as text (the port of `types_typescript.mjs`'s scanners): the
//! name declared at a position, the names a type is made of at its top level, heritage clauses.
//! Offsets are bytes; identifiers are ASCII (`[A-Za-z_$][\w$]*`).

mod members;
mod names;

pub(crate) use members::{alias_members, heritage, top_level_names};
pub(crate) use names::{NameAt, in_import, key_position, name_at};

fn at(text: &str, i: usize) -> u8 {
    text.as_bytes().get(i).copied().unwrap_or(0)
}

fn is_quote(c: u8) -> bool {
    c == b'"' || c == b'\'' || c == b'`'
}

/// Whether `=>` is at `i`.
fn arrow_at(text: &str, i: usize) -> bool {
    text.as_bytes().get(i..).is_some_and(|s| s.starts_with(b"=>"))
}

/// The offset of the first byte at or after `i` that is not whitespace or a comment.
pub(crate) fn skip_trivia(text: &str, mut i: usize) -> usize {
    let b = text.as_bytes();
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b[i.min(b.len())..].starts_with(b"//") {
            i = text[i..].find('\n').map_or(b.len(), |n| i + n + 1);
        } else if b[i.min(b.len())..].starts_with(b"/*") {
            i = text[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
        } else {
            return i;
        }
    }
}

/// The offset just past the string literal starting at `i` (its quote).
fn skip_string(text: &str, i: usize) -> usize {
    let b = text.as_bytes();
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'\\' {
            j += 1;
        } else if b[j] == q {
            return j + 1;
        }
        j += 1;
    }
    b.len()
}

/// The code bytes of `text` from `i` to `to`, each with its offset: comments are skipped and a string literal is
/// one byte, its quote. Setting `i` moves on.
struct Code<'a> {
    text: &'a str,
    i: usize,
    to: usize,
}

impl<'a> Code<'a> {
    fn new(text: &'a str, i: usize, to: usize) -> Code<'a> {
        Code { text, i, to }
    }
}

impl Iterator for Code<'_> {
    type Item = (usize, u8);

    fn next(&mut self) -> Option<(usize, u8)> {
        let j = skip_trivia(self.text, self.i);
        if j >= self.to {
            return None;
        }
        let c = at(self.text, j);
        self.i = if is_quote(c) { skip_string(self.text, j) } else { j + 1 };
        Some((j, c))
    }
}

/// The offset just past the group (`<>`, `()`, `[]`, `{}`) opening at `i`; `=>` is not a `>`.
fn skip_group(text: &str, i: usize, to: usize) -> usize {
    let mut depth = 0i32;
    let mut code = Code::new(text, i, to);
    while let Some((j, c)) = code.next() {
        if arrow_at(text, j) {
            code.i = j + 2;
        } else if b"<([{".contains(&c) {
            depth += 1;
        } else if b">)]}".contains(&c) {
            depth -= 1;
            if depth == 0 {
                return j + 1;
            }
        }
    }
    to
}

/// The offset just past what starts at `j`: a group, a string or a byte.
fn skip_one(text: &str, j: usize, to: usize) -> usize {
    match at(text, j) {
        c if is_quote(c) => skip_string(text, j),
        c if b"<([{".contains(&c) => skip_group(text, j, to),
        _ => j + 1,
    }
}

/// The last offset at or before `max_start` where `needle` starts.
fn rfind_from(text: &str, needle: &str, max_start: usize) -> Option<usize> {
    let end = (max_start + needle.len()).min(text.len());
    text.as_bytes()[..end].windows(needle.len()).rposition(|w| w == needle.as_bytes())
}

//! The names a type is made of at its top level, and the names a class or interface header extends.

use std::collections::HashSet;

use super::{Code, arrow_at, at, skip_group, skip_one, skip_trivia};
use crate::lsp::word_at_index;
use forge_core::text::Dollar;

/// Whether `word` is one of a type that names no declaration.
fn is_type_word(word: &str) -> bool {
    matches!(
        word,
        "string"
            | "number"
            | "boolean"
            | "bigint"
            | "symbol"
            | "object"
            | "unknown"
            | "any"
            | "never"
            | "void"
            | "null"
            | "undefined"
            | "true"
            | "false"
            | "this"
            | "readonly"
            | "unique"
            | "asserts"
            | "is"
            | "infer"
            | "new"
            | "abstract"
    )
}

/// The name after a `.` at `j` (trivia around it allowed): its offset and the name.
fn member(text: &str, j: usize) -> Option<(usize, &str)> {
    let dot = skip_trivia(text, j);
    if at(text, dot) != b'.' {
        return None;
    }
    let k = skip_trivia(text, dot + 1);
    word_at_index(text, k, Dollar::Letter).map(|w| (k, w))
}

/// The type reference starting with the word `m` at `i`: the offset of its last name (none for an `import("…")` with
/// no member) and its end.
fn reference(text: &str, i: usize, m: &str, to: usize) -> (Option<usize>, usize) {
    let mut last = Some(i);
    let mut j = i + m.len();
    if m == "import" && at(text, skip_trivia(text, j)) == b'(' {
        j = skip_group(text, skip_trivia(text, j), to);
        last = None;
    }
    while let Some((k, name)) = member(text, j) {
        last = Some(k);
        j = k + name.len();
    }
    (last, j)
}

/// The offset of the first code after `j`, past type arguments.
fn past_type_args(text: &str, j: usize, to: usize) -> usize {
    let after = skip_trivia(text, j);
    if at(text, after) == b'<' { skip_trivia(text, skip_group(text, after, to)) } else { after }
}

/// The offsets of the names a type expression (`from`..`to`) is made of at its top level.
pub(crate) fn top_level_names(text: &str, from: usize, to: usize, skip: &HashSet<String>) -> Vec<usize> {
    let mut out = Vec::new();
    let mut operand = false;
    let mut code = Code::new(text, from, to);
    while let Some((i, c)) = code.next() {
        match c {
            b'?' => return Vec::new(),          // a conditional type
            b'=' if arrow_at(text, i) => break, // a function type's result
            b'(' if arrow_at(text, skip_trivia(text, skip_group(text, i, to))) => break, // a function type
            b'<' | b'[' | b'{' => code.i = skip_group(text, i, to),
            _ if word_at_index(text, i, Dollar::Letter) == Some("extends") => return Vec::new(), // a conditional type
            _ => {
                let Some(m) = word_at_index(text, i, Dollar::Letter) else { continue };
                let (last, end) = reference(text, i, m, to);
                if m == "typeof" || m == "keyof" {
                    operand = true;
                    code.i = end;
                    continue;
                }
                code.i = past_type_args(text, end, to);
                let named = last != Some(i) || !(is_type_word(m) || skip.contains(m));
                if !operand && at(text, code.i) != b'[' && named {
                    out.extend(last);
                }
                operand = false;
            }
        }
    }
    out
}

/// The names of the type parameters of the group `open`..`end`.
fn type_params(text: &str, open: usize, end: usize) -> HashSet<String> {
    let mut params = HashSet::new();
    let mut j = skip_trivia(text, open + 1);
    while j + 1 < end {
        params.extend(word_at_index(text, j, Dollar::Letter).map(str::to_owned));
        while j + 1 < end && at(text, j) != b',' {
            j = skip_one(text, j, end);
        }
        j = skip_trivia(text, j + 1);
    }
    params
}

/// Whether the trivia `j`..`k` in a type alias body from `from` ends it: a line break the body does not continue past.
fn ends_line(text: &str, from: usize, j: usize, k: usize) -> bool {
    let before = text[from..j].trim_end();
    let continues = before.as_bytes().last().is_none_or(|c| b"&|=,<(".contains(c));
    text[j..k].contains('\n') && !continues && !text[k..].starts_with(['&', '|'])
}

/// Where the type alias body from `from` ends: at a `;`, a closer, or a line break that ends it.
fn body_end(text: &str, from: usize) -> usize {
    let len = text.len();
    let mut j = from;
    while j < len {
        let k = skip_trivia(text, j);
        if k == j {
            if b";)]}".contains(&at(text, j)) {
                return j;
            }
            j = skip_one(text, j, len);
        } else if ends_line(text, from, j, k) {
            return j;
        } else {
            j = k;
        }
    }
    len
}

/// The offsets of the names a type alias's body is made of at its top level, from the end of its
/// name, past its type parameters, to the end of its statement.
pub(crate) fn alias_members(text: &str, from: usize) -> Vec<usize> {
    let mut i = skip_trivia(text, from);
    let mut params = HashSet::new();
    if at(text, i) == b'<' {
        let end = skip_group(text, i, text.len());
        params = type_params(text, i, end);
        i = skip_trivia(text, end);
    }
    if at(text, i) != b'=' || arrow_at(text, i) {
        return Vec::new();
    }
    top_level_names(text, i + 1, body_end(text, i + 1), &params)
}

/// The offsets of the names a class or interface header extends or implements.
pub(crate) fn heritage(text: &str, from: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut list = false;
    let mut code = Code::new(text, from, text.len());
    while let Some((i, c)) = code.next() {
        match c {
            b'=' if arrow_at(text, i) => code.i = i + 2,
            b'{' | b';' | b'=' if depth == 0 => break,
            b'<' | b'(' | b'[' | b'{' => depth += 1,
            b'>' | b')' | b']' | b'}' => depth -= 1,
            _ => {
                let Some(m) = word_at_index(text, i, Dollar::Letter) else { continue };
                let keyword = m == "extends" || m == "implements";
                code.i = i + m.len();
                if depth == 0 && list && !keyword {
                    let (last, end) = reference(text, i, m, text.len());
                    out.extend(last);
                    code.i = end;
                }
                list |= depth == 0 && keyword;
            }
        }
    }
    out
}

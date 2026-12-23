//! The name declared at an offset, and where a name is (an import clause, an object literal's key).

use super::{Code, at, rfind_from, skip_group, skip_trivia};
use forge_core::text::{Dollar, floor_char, is_word};

use crate::lsp::word_at_index;

const KEYWORDS: &[&str] = &[
    "export",
    "declare",
    "default",
    "abstract",
    "async",
    "class",
    "interface",
    "type",
    "enum",
    "const",
    "let",
    "var",
    "function",
    "namespace",
    "module",
];

/// Each `type <Name>` head before `index`: (the end of the name, the name).
fn type_heads(text: &str, index: usize) -> Vec<(usize, &str)> {
    let head = &text[..index.min(text.len())];
    let b = head.as_bytes();
    head.match_indices("type")
        .filter(|&(s, _)| !head[..s].ends_with(|c| is_word(c, Dollar::Sign)))
        .filter_map(|(s, _)| {
            let i = s + 4 + b[s + 4..].iter().take_while(|c| c.is_ascii_whitespace()).count();
            let name = word_at_index(head, i, Dollar::Letter).filter(|_| i > s + 4)?;
            Some((i + name.len(), name))
        })
        .collect()
}

/// Whether the statement from `from` ends before `to`: at a `;` at its top level or at the closer of a group it is in.
fn ends_before(text: &str, from: usize, to: usize) -> bool {
    let mut depth = 0i32;
    for (_, c) in Code::new(text, from, to) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b';' if depth == 0 => return true,
            _ => {}
        }
        if depth < 0 {
            return true;
        }
    }
    false
}

/// The name of the type alias whose body holds `index`, the start of an anonymous type.
fn enclosing_alias(text: &str, index: usize) -> Option<String> {
    let holds = |head_end: usize| {
        let mut i = skip_trivia(text, head_end);
        if at(text, i) == b'<' {
            i = skip_trivia(text, skip_group(text, i, index));
        }
        at(text, i) == b'=' && at(text, i + 1) != b'>' && i < index && !ends_before(text, i + 1, index)
    };
    type_heads(text, index).into_iter().rev().find(|&(end, _)| holds(end)).map(|(_, name)| name.to_owned())
}

/// The declared name at an offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NameAt {
    pub(crate) name: String,
    /// Where a class or interface header's heritage (or an alias's type parameters) starts; none
    /// for an anonymous type named by its alias.
    pub(crate) end: Option<usize>,
    pub(crate) alias: bool,
}

fn preceded_by_type(text: &str, i: usize) -> bool {
    let s = &text[floor_char(text, i.saturating_sub(64))..i];
    let t = s.trim_end_matches(|c: char| c.is_ascii_whitespace());
    t.len() < s.len() && t.ends_with("type") && !t[..t.len() - 4].ends_with(|c| is_word(c, Dollar::Sign))
}

/// The declared name at `index` (keywords and comments skipped).
pub(crate) fn name_at(text: &str, index: usize) -> Option<NameAt> {
    let mut alias = false;
    let mut i = skip_trivia(text, index);
    while i < text.len() {
        let Some(m) = word_at_index(text, i, Dollar::Letter) else {
            return enclosing_alias(text, i).map(|name| NameAt { name, end: None, alias: false });
        };
        if !KEYWORDS.contains(&m) {
            return Some(NameAt {
                name: m.to_owned(),
                end: Some(i + m.len()),
                alias: alias || preceded_by_type(text, i),
            });
        }
        alias = m == "type";
        i = skip_trivia(text, i + m.len());
    }
    None
}

/// Whether `index` is in the clause of an import declaration.
pub(crate) fn in_import(text: &str, index: usize) -> bool {
    let b = text.as_bytes();
    let keyword =
        |&i: &usize| !text[..i].ends_with(|c| is_word(c, Dollar::Letter)) && at(text, i + 6).is_ascii_whitespace();
    let earlier = |&i: &usize| i.checked_sub(1).and_then(|p| rfind_from(text, "import", p));
    let Some(i) = std::iter::successors(rfind_from(text, "import", index), earlier).find(keyword) else {
        return false;
    };
    let clause = b.get(i + 6..index.min(b.len())).unwrap_or_default();
    if clause.iter().any(|c| b";'\"`()=".contains(c)) {
        return false;
    }
    // the keyword starts a statement
    let before = &b[i.saturating_sub(200)..i];
    let code = before.trim_ascii_end();
    code.last().is_none_or(|c| b";}".contains(c)) || before[code.len()..].contains(&b'\n')
}

/// The last byte before `i` that is not whitespace or in a block comment.
fn code_before(text: &str, mut i: usize) -> Option<u8> {
    loop {
        let code = text.as_bytes()[..i].trim_ascii_end();
        if !code.ends_with(b"*/") {
            return code.last().copied();
        }
        i = rfind_from(text, "/*", code.len().checked_sub(3)?)?;
    }
}

/// Whether a name (`start`..`end`) is in the position of an object literal's key.
pub(crate) fn key_position(text: &str, start: usize, end: usize) -> bool {
    if !matches!(code_before(text, start), Some(b'{' | b',')) {
        return false;
    }
    let after = skip_trivia(text, end);
    match at(text, after) {
        b':' => at(text, after + 1) != b':',
        b',' | b'}' => true,
        _ => false,
    }
}

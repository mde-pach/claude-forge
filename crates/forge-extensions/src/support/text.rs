//! Small text helpers: repository paths, whole-word matches.

pub(crate) use forge_core::relpath::{ancestors, dir_of, join};

/// Whether `c` is part of a JavaScript (or Python) identifier.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// The byte offsets of `id` as a whole word in `text`.
pub(crate) fn occurrences<'t>(text: &'t str, id: &'t str) -> impl Iterator<Item = usize> + 't {
    text.match_indices(id).map(|(i, _)| i).filter(move |&i| {
        let before = text[..i].chars().next_back();
        let after = text[i + id.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

/// Whether `id` occurs in `text` as a whole word.
pub(crate) fn has_word(text: &str, id: &str) -> bool {
    occurrences(text, id).next().is_some()
}

/// A 1-based line number as a candidate's line.
pub(crate) fn line_no(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// A list for the person: `a`, `a and b`, `a, b and c`.
pub(crate) fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

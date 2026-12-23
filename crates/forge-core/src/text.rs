//! Texts made of parts: a request, a context, a message (05, 09).

/// What separates two parts: one blank line.
pub const PARAGRAPH_BREAK: &str = "\n\n";

/// The parts as one text: blank parts dropped, the others joined by one blank line; `None` when none is left. The one
/// join of a hook's context and message parts, a trigger's request parts and the capabilities given.
pub fn paragraphs<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> Option<String> {
    let parts: Vec<S> = parts.into_iter().filter(|p| !p.as_ref().trim().is_empty()).collect();
    (!parts.is_empty()).then(|| parts.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(PARAGRAPH_BREAK))
}

/// A list for the person: `a`, `a and b`, `a, b and c`.
pub fn and_list<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => String::new(),
        [a] => a.as_ref().to_owned(),
        [rest @ .., last] => {
            format!("{} and {}", rest.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", "), last.as_ref())
        }
    }
}

/// Whether `c` is part of an identifier (`$` too, as in JavaScript).
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The byte offsets of `word` in `text`, where no identifier character is next to it; none of an empty word.
pub fn occurrences<'t>(text: &'t str, word: &'t str) -> impl Iterator<Item = usize> + 't {
    text.match_indices(word).map(|(i, _)| i).filter(move |&i| {
        let (before, after) = (text[..i].chars().next_back(), text[i + word.len()..].chars().next());
        !word.is_empty() && !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

/// Whether `word` occurs in `text` as a whole word.
pub fn has_word(text: &str, word: &str) -> bool {
    occurrences(text, word).next().is_some()
}

/// The character boundary of `text` at or before byte `index` (its end, past it).
pub fn floor_char(text: &str, index: usize) -> usize {
    (0..=index.min(text.len())).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0)
}

/// The first `max` of `items`, then, when some are left out, what `more` says of how many.
pub fn shortened<S: AsRef<str>>(items: &[S], max: usize, more: impl FnOnce(usize) -> String) -> Vec<String> {
    let mut out: Vec<String> = items.iter().take(max).map(|i| i.as_ref().to_owned()).collect();
    if items.len() > max {
        out.push(more(items.len() - max));
    }
    out
}

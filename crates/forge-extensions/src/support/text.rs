//! Small text helpers: repository paths, whole-word matches.

/// The directory part of a unit-relative path (`""` for a file at the unit's top).
pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// `dir` and each directory above it, the unit's top (`""`) last: where "the nearest X at or above" looks.
pub(crate) fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(dir);
    std::iter::from_fn(move || {
        let d = next?;
        next = (!d.is_empty()).then(|| dir_of(d));
        Some(d)
    })
}

/// The file name of a path.
pub(crate) fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `dir/name`; `name` alone when `dir` is the unit's top (`""` or `.`).
pub(crate) fn join(dir: &str, name: &str) -> String {
    match dir {
        "" | "." => name.to_owned(),
        d => format!("{}/{name}", d.trim_end_matches('/')),
    }
}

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

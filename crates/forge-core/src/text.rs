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

//! Small readers the shell modules shared: cached regexes, durations, versions, word matches.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use regex::Regex;

static CACHE: LazyLock<Mutex<HashMap<String, &'static Regex>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// A regex compiled once (patterns are the crate's own literals or built from them).
pub fn re(pattern: &str) -> &'static Regex {
    let mut m = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = m.get(pattern) {
        return r;
    }
    let r: &'static Regex = Box::leak(Box::new(
        Regex::new(pattern).unwrap_or_else(|_| Regex::new("[^\\s\\S]").expect("regex")),
    ));
    m.insert(pattern.to_owned(), r);
    r
}

/// Whether `id` occurs in `s` as a whole word, `word` telling which characters make words.
pub fn has_word(s: &str, id: &str, word: fn(char) -> bool) -> bool {
    occurrences(s, id, word).next().is_some()
}

/// The byte offsets of `id` as a whole word in `s`.
pub fn occurrences<'a>(
    s: &'a str,
    id: &'a str,
    word: fn(char) -> bool,
) -> impl Iterator<Item = usize> + 'a {
    s.match_indices(id).map(|(i, _)| i).filter(move |&i| {
        let before = s[..i].chars().next_back();
        let after = s[i + id.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

#[cfg(test)]
pub fn py_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn js_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

pub use forge_core::text::dir as dirname;

pub fn basename(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

pub use forge_core::text::join;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers() {
        assert!(has_word("a foo_b foo", "foo", py_word));
        assert!(!has_word("foo_b", "foo", py_word));
    }
}

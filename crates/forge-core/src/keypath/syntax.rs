//! How a key path is written: its text split into segments, each read as what it selects, and a name quoted where the
//! language gives its characters a meaning.

use std::borrow::Cow;

use super::{Filter, KeyPath, Seg, Sel};
use crate::pattern::{Pattern, RE};

/// The characters of `s` outside quotes, where `\` escapes the next one, each with where it is.
fn outside_quotes(s: &str) -> impl DoubleEndedIterator<Item = (usize, char)> {
    let (mut quote, mut escaped) = (false, false);
    let outside = s.char_indices().filter(move |(_, c)| {
        let was = quote;
        match c {
            _ if escaped => escaped = false,
            '\\' if quote => escaped = true,
            '"' => quote = !quote,
            _ => {}
        }
        !was && !quote
    });
    outside.collect::<Vec<_>>().into_iter()
}

/// `s` split on `sep` outside quotes (where `\` escapes the next character), braces and brackets.
pub(super) fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth) = (0, 0i32);
    for (i, c) in outside_quotes(s) {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// The segment `part` writes: what it selects, then its filters.
pub(super) fn seg(part: &str) -> Result<Seg, String> {
    let mut body = part.trim();
    let mut filters = Vec::new();
    while let Some(held) = body.strip_suffix(']')
        && let Some((open, _)) = outside_quotes(held).rfind(|(_, c)| *c == '[')
    {
        filters.insert(0, filter(&held[open + 1..])?);
        body = &held[..open];
    }
    let sel = if body.is_empty() && !filters.is_empty() { Sel::Itself } else { selected(body)? };
    Ok(Seg { sel, filters })
}

/// The filter `written` between brackets.
fn filter(written: &str) -> Result<Filter, String> {
    let is = outside_quotes(written).find(|(_, c)| *c == '=');
    let (is, _) = is.ok_or_else(|| format!("filter [{written}] is [key=value], [key!=value] or [key=*]"))?;
    let (key, value) = (&written[..is], &written[is + 1..]);
    let not = key.strip_suffix('!');
    if value == "*" && not.is_none() {
        return Ok(Filter::Index(unquote(key).unwrap_or_else(|| key.to_owned())));
    }
    let key = KeyPath::parse(not.unwrap_or(key))?;
    Ok(Filter::Is { key, value: value.trim_matches('"').to_owned(), not: not.is_some() })
}

/// What a segment without its filters selects.
fn selected(body: &str) -> Result<Sel, String> {
    if let Some(names) = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')) {
        return Ok(Sel::Set(names.split(',').map(|n| n.trim().trim_matches('"').to_owned()).collect()));
    }
    match body {
        "" => Err("an empty segment".into()),
        "*" => Ok(Sel::Any),
        "**" => Ok(Sel::Below),
        _ if body.starts_with('"') => quoted(body),
        _ if body.starts_with(RE) => Err(format!("write the regular expression {body} in quotes")),
        _ => Ok(Sel::Name(body.to_owned())),
    }
}

/// What a segment in quotes selects: the keys a regular expression matches (`"re:<regex>"`, its own escapes kept),
/// else the one it names.
fn quoted(body: &str) -> Result<Sel, String> {
    let inner = body.strip_prefix('"').and_then(|b| b.strip_suffix('"'));
    match inner.and_then(Pattern::after_re) {
        Some(re) => re.map(Sel::Re).map_err(|e| e.to_string()),
        None => unquote(body).map(Sel::Name).ok_or_else(|| format!("{body} is not one quoted name")),
    }
}

/// A quoted name's text: `"…"` whole, `\"`, `\\` and `\:` read as `"`, `\` and `:`; `None` when `quoted` is not one
/// quoted name.
fn unquote(quoted: &str) -> Option<String> {
    let mut chars = quoted.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return chars.next().is_none().then_some(out),
            '\\' => match chars.next()? {
                c @ ('"' | '\\' | ':') => out.push(c),
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

/// Whether a name must be quoted to be read as itself: it is empty, has space at an end (segments are trimmed), starts
/// with `re:`, or holds a character the language gives a meaning (spec 04 Formats "Key path").
fn needs_quotes(name: &str) -> bool {
    name.is_empty()
        || name.trim() != name
        || name.starts_with(RE)
        || name.chars().any(|c| matches!(c, '.' | '|' | '*' | '"' | '[' | ']' | '{' | '}' | ',' | '=' | '\\'))
}

/// The segment that names `name`: quoted where the language would not read it as a plain name, its `"` and `\` escaped,
/// and the `:` of one that starts with `re:`.
pub(super) fn written(name: &str) -> Cow<'_, str> {
    if !needs_quotes(name) {
        return Cow::Borrowed(name);
    }
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    Cow::Owned(match escaped.strip_prefix(RE) {
        Some(rest) => format!("\"re\\:{rest}\""),
        None => format!("\"{escaped}\""),
    })
}

/// The paths a key path of several alternatives is (`a.b|c`), as written.
pub fn alternatives_of(path: &str) -> Vec<&str> {
    split_top(path, '|')
}

/// The names of a key path that names one key, for a text whose names are templates: `rules."{plugin}/{name}"` is
/// `rules` and `{plugin}/{name}`. A name with a character the language gives a meaning, its braces aside, is quoted.
pub fn names_of(path: &str) -> Result<Vec<String>, String> {
    let name = |part: &str| {
        let part = part.trim();
        if part.starts_with('"') {
            return match quoted(part).map_err(|e| format!("key {path}: {e}"))? {
                Sel::Name(name) => Ok(name),
                _ => Err(format!("key {path}: {part} is not a name")),
            };
        }
        if needs_quotes(&part.replace(['{', '}'], "")) {
            return Err(format!("key {path}: write the name {part:?} in quotes"));
        }
        Ok(part.to_owned())
    };
    split_top(path, '.').into_iter().map(name).collect()
}

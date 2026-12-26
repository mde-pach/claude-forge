//! Java's `.properties` files: a name, then `=`, `:` or a blank, then its value; a line ending with `\` goes on
//! below; `#` and `!` start a comment. The dots of a name join levels ([`crate::dotted`]).

use serde_json::{Map, Value};

use crate::dotted;
use crate::keypath::Segments;

/// One entry, and the index of the line it starts at.
struct Entry {
    line: usize,
    name: String,
    value: String,
}

fn entries(text: &str) -> Vec<Entry> {
    let mut lines = text.lines().enumerate();
    let mut out = Vec::new();
    while let Some((line, first)) = lines.next() {
        let first = first.trim_start();
        if first.is_empty() || first.starts_with(['#', '!']) {
            continue;
        }
        let mut whole = first.to_owned();
        while (whole.len() - whole.trim_end_matches('\\').len()) % 2 == 1 {
            whole.pop();
            let Some((_, more)) = lines.next() else { break };
            whole.push_str(more.trim_start());
        }
        let (name, value) = whole.split_at(name_end(&whole));
        let value = value.trim_start();
        let value = value.strip_prefix(['=', ':']).unwrap_or(value).trim();
        out.push(Entry { line, name: unescaped(name), value: unescaped(value) });
    }
    out
}

/// Where the name `line` starts with ends: at the first `=`, `:` or blank no `\` is before.
fn name_end(line: &str) -> usize {
    let mut escaped = false;
    let end = line.char_indices().find(|&(_, c)| {
        let ends = !escaped && (matches!(c, '=' | ':') || c.is_whitespace());
        escaped = c == '\\' && !escaped;
        ends
    });
    end.map_or(line.len(), |(at, _)| at)
}

fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\u{c}'),
            Some('u') => {
                let code: String = chars.by_ref().take(4).collect();
                let read = u32::from_str_radix(&code, 16).ok().and_then(char::from_u32);
                out.push(read.unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The entries by their names as written; the last of a name's.
fn flat(entries: Vec<Entry>) -> Value {
    Value::Object(entries.into_iter().map(|e| (e.name, Value::String(e.value))).collect::<Map<_, _>>())
}

/// `text` as JSON: a level for each part of a name, each value a text without the blanks around it.
pub fn parse(text: &str) -> Value {
    dotted::nested(flat(entries(text)))
}

/// The line (from 1) in `text` of the entry `path` names in [`parse`]'s JSON.
pub fn line_of(text: &str, path: &Segments) -> Option<u32> {
    let name = dotted::written(&flat(entries(text)), path.segments())?;
    let entry = entries(text).into_iter().rfind(|e| name == [e.name.as_str()])?;
    Some(crate::lines::number(entry.line))
}

/// `text` with an entry for `path` at its end; `None` when it has one, or levels below it.
pub fn add(text: &str, path: &Segments, value: &str) -> Option<String> {
    if path.get(&parse(text)).is_some() {
        return None;
    }
    let name = escaped(&path.segments().join("."), &['=', ':', ' ', '#', '!']);
    let end = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    Some(format!("{text}{end}{name}={}\n", escaped(value, &[])))
}

fn escaped(text: &str, signs: &[char]) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\\' => out.push_str("\\\\"),
            c if signs.contains(&c) => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}

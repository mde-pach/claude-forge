//! Diagnostics forms (06.78–06.82): how a tool's plain output names files, locations, summaries, fixes and
//! unresolved imports. They read an operation that has no reader (06.80), with exactly the forms of the tools
//! the enforcement calls; the location form `path:line[:column]` always applies.

use std::sync::OnceLock;

use fancy_regex::Regex;
pub use forge_packs::model::tool_diagnostics::{DiagLine, Diagnostics, Fixes, Unresolved};

use super::Hit;

/// The location form that always applies (06.80): `path:line[:column][:] message`.
fn location_form() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?P<path>[^\s:]+\.[^\s:]+):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$").ok()
    })
    .as_ref()
}

/// The hit of a matched line: at `path` (the file a header line named), else at its `path` group.
fn hit_of(c: &fancy_regex::Captures<'_, str>, path: Option<&str>, message: Option<&str>, raw: &str) -> Option<Hit> {
    let path = path.or_else(|| c.name("path").map(|m| m.as_str()))?.to_owned();
    let line = c.name("line").and_then(|m| m.as_str().parse().ok());
    let column = c.name("column").and_then(|m| m.as_str().parse().ok());
    let code = c.name("code").map(|m| m.as_str().to_owned());
    let text = match message {
        Some(t) => t.to_owned(),
        None => c.name("message").map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
    };
    Some(Hit::located(path, line, column, code, text))
}

/// Reads the output of an operation that has no reader (06.80) with the diagnostics form of its tool:
/// summary lines dropped (a run that printed only summary lines keeps them as one finding, 06.78), each line
/// matched against the tools' line forms, then the location form. Lines nothing matches are left to the phase's
/// excerpt (chapter 08).
pub fn read_plain(form: &Diagnostics, text: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut summaries = Vec::new();
    let mut other = false;
    // the file the last header line named, for the grouped lines below it
    let mut under: Option<String> = None;
    for raw in text.lines().filter(|raw| !raw.trim().is_empty()) {
        if form.is_summary(raw) {
            summaries.push(raw.trim().to_owned());
            continue;
        }
        other = true;
        match grouped(form, raw, under.as_deref()) {
            Some(Grouped::Header(path)) => under = Some(path),
            Some(Grouped::Hit(hit)) => hits.push(hit),
            None => hits.extend(ungrouped(form, raw)),
        }
    }
    if !other && !summaries.is_empty() {
        hits.push(Hit::whole(summaries.join("\n")));
    }
    hits
}

/// What a line is to the grouped forms.
enum Grouped {
    /// A header naming the file of the lines below it.
    Header(String),
    /// A hit in the file the last header named.
    Hit(Hit),
}

fn grouped(form: &Diagnostics, raw: &str, under: Option<&str>) -> Option<Grouped> {
    for l in &form.lines {
        let Some(h) = &l.header else { continue };
        if let Some(p) = captures(h.regex(), raw).and_then(|c| c.name("path")) {
            return Some(Grouped::Header(p.as_str().to_owned()));
        }
        if let (Some(path), Some(c)) = (under, captures(l.pattern.regex(), raw)) {
            return hit_of(&c, Some(path), l.message.as_deref(), raw).map(Grouped::Hit);
        }
    }
    None
}

/// The hit of a line by the first line form of no group that matches it, else by the location form.
fn ungrouped(form: &Diagnostics, raw: &str) -> Option<Hit> {
    let mut own = form.lines.iter().filter(|l| l.header.is_none());
    own.find_map(|l| hit_of(&captures(l.pattern.regex(), raw)?, None, l.message.as_deref(), raw))
        .or_else(|| hit_of(&captures(location_form()?, raw)?, None, None, raw))
}

fn captures<'t>(re: &Regex, text: &'t str) -> Option<fancy_regex::Captures<'t, str>> {
    re.captures(text).ok().flatten()
}

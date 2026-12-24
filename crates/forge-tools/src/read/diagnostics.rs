//! Diagnostics forms (06.78–06.82): how a tool's plain output names files, locations, summaries, fixes and
//! unresolved imports. They read an operation that has no reader (06.80), with exactly the forms of the tools
//! the enforcement calls; the location form `path:line[:column]` always applies.

use forge_core::pattern::{self, Captures, Fixed};
use forge_core::template::Template;
pub use forge_packs::model::tool_diagnostics::{DiagLine, Diagnostics, Fixes, Unresolved};

use forge_packs::model::tool_reader::FieldHole;

use super::Hit;

/// The location form that always applies (06.80): `path:line[:column][:] message`.
static LOCATION: Fixed =
    pattern::fixed(r"^(?P<path>[^\s:]+\.[^\s:]+):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$");

/// The hit of a matched line: at `path` (the file a header line named), else at its `path` group; about no file for a
/// form without one.
fn hit_of(c: &Captures<'_>, path: Option<&str>, message: Option<&Template<FieldHole>>, raw: &str) -> Hit {
    let path = path.or_else(|| c.name("path").map(|m| m.as_str())).map(str::to_owned);
    let line = c.name("line").and_then(|m| m.as_str().parse().ok());
    let column = c.name("column").and_then(|m| m.as_str().parse().ok());
    let code = c.name("code").map(|m| m.as_str().to_owned());
    let text = match message {
        Some(t) => t.fill(|h| c.name(h.as_str()).map_or("", |m| m.as_str()).into()),
        None => c.name("message").map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
    };
    match path {
        Some(path) => Hit::located(path, line, column, code, text),
        None => Hit::whole(text),
    }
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
        if let Some(path) = h.named(raw, "path") {
            return Some(Grouped::Header(path.to_owned()));
        }
        if let (Some(path), Some(c)) = (under, l.pattern.captures(raw)) {
            return Some(Grouped::Hit(hit_of(&c, Some(path), l.message.as_ref(), raw)));
        }
    }
    None
}

/// The hit of a line by the first line form of no group that matches it, else by the location form.
fn ungrouped(form: &Diagnostics, raw: &str) -> Option<Hit> {
    let mut own = form.lines.iter().filter(|l| l.header.is_none());
    own.find_map(|l| Some(hit_of(&l.pattern.captures(raw)?, None, l.message.as_ref(), raw)))
        .or_else(|| Some(hit_of(&LOCATION.captures(raw)?, None, None, raw)))
}

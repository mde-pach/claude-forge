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

fn hit_of(c: &fancy_regex::Captures<'_, str>, message: Option<&str>, raw: &str) -> Option<Hit> {
    let path = c.name("path")?.as_str().to_owned();
    let line = c.name("line").and_then(|m| m.as_str().parse().ok());
    let column = c.name("column").and_then(|m| m.as_str().parse().ok());
    let code = c.name("code").map(|m| m.as_str().to_owned());
    let text = match message {
        Some(t) => t.to_owned(),
        None => c.name("message").map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
    };
    Some(Hit::located(path, line, column, code, text))
}

/// Reads the output of an operation that has no reader (06.80) with `forms` (the tools the enforcement calls):
/// summary lines dropped (a run that printed only summary lines keeps them as one finding, 06.78), each line
/// matched against the tools' line forms, then the location form. Lines nothing matches are left to the phase's
/// excerpt (chapter 08).
pub fn read_plain(forms: &[&Diagnostics], text: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut summaries = Vec::new();
    let mut other = false;
    // the file the last header line named, for the grouped lines below it
    let mut under: Option<String> = None;
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        if forms.iter().any(|f| f.is_summary(raw)) {
            summaries.push(raw.trim().to_owned());
            continue;
        }
        other = true;
        let grouped = forms.iter().flat_map(|f| f.lines.iter()).filter_map(|l| l.header.as_ref().map(|h| (h, l)));
        let mut header_line = false;
        let mut in_group = None;
        for (h, l) in grouped {
            if let Ok(Some(c)) = h.regex().captures(raw)
                && let Some(p) = c.name("path")
            {
                under = Some(p.as_str().to_owned());
                header_line = true;
                break;
            }
            if let (Some(path), Ok(Some(c))) = (under.as_ref(), l.pattern.regex().captures(raw)) {
                let line = c.name("line").and_then(|m| m.as_str().parse().ok());
                let column = c.name("column").and_then(|m| m.as_str().parse().ok());
                let code = c.name("code").map(|m| m.as_str().to_owned());
                let text = match &l.message {
                    Some(t) => t.clone(),
                    None => c.name("message").map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
                };
                in_group = Some(Hit::located(path.clone(), line, column, code, text));
                break;
            }
        }
        if header_line {
            continue;
        }
        if let Some(hit) = in_group {
            hits.push(hit);
            continue;
        }
        let own = forms.iter().flat_map(|f| f.lines.iter()).filter(|l| l.header.is_none()).find_map(|l| {
            let c = l.pattern.regex().captures(raw).ok()??;
            hit_of(&c, l.message.as_deref(), raw)
        });
        let hit = own.or_else(|| {
            let c = location_form()?.captures(raw).ok()??;
            hit_of(&c, None, raw)
        });
        hits.extend(hit);
    }
    if !other && !summaries.is_empty() {
        hits.push(Hit::whole(summaries.join("\n")));
    }
    hits
}

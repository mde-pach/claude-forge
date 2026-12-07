//! A reader's line part (06.75–06.79): the patterns read on the output's lines, a GitHub annotation's fields, or
//! a JSON report's items, made into hits.

use std::collections::BTreeMap;
use std::path::Path;

use fancy_regex::Regex;
use forge_core::output::Severity;

use super::{Format, Hit, LinePattern, LineRead, LineRole, Locating, Once, ReadContext, json};

fn fields_of(re: &Regex, text: &str) -> Option<Fields> {
    let c = re.captures(text).ok()??;
    let mut f = BTreeMap::new();
    for name in re.capture_names().flatten() {
        if let Some(m) = c.name(name) {
            f.insert(name.to_owned(), m.as_str().to_owned());
        }
    }
    Some(f)
}

fn plain(fields: &Fields) -> impl Fn(&str) -> Option<String> + '_ {
    move |n| Some(fields.get(n).cloned().unwrap_or_default())
}

/// The fields of a GitHub annotation line (`::error file=…,line=…,title=…::message`): `level`, each `key=value`,
/// `message`, and `path`, `column`, `code` for `file`, `col`, `title`.
fn annotation(l: &str) -> Option<Fields> {
    let rest = l.strip_prefix("::")?;
    let (level, rest) = rest.split_once(' ')?;
    if !matches!(level, "error" | "warning" | "notice") {
        return None;
    }
    let (meta, msg) = rest.split_once("::").unwrap_or((rest, ""));
    let mut f = BTreeMap::new();
    f.insert("level".to_owned(), level.to_owned());
    for kv in meta.split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            f.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    for (from, to) in [("file", "path"), ("col", "column"), ("title", "code")] {
        if let Some(v) = f.get(from).cloned() {
            f.entry(to.to_owned()).or_insert(v);
        }
    }
    f.insert("message".to_owned(), msg.to_owned());
    Some(f)
}

/// The 1-based line of the repository file `path` that first holds `needle` in quotes.
fn line_quoting(root: &Path, path: &str, needle: &str) -> Option<u32> {
    let text = std::fs::read_to_string(root.join(path)).ok()?;
    let quoted = [format!("\"{needle}\""), format!("'{needle}'"), format!("`{needle}`")];
    let i = text.lines().position(|l| quoted.iter().any(|q| l.contains(q.as_str())))?;
    u32::try_from(i + 1).ok()
}

/// Reads a report's text (or the output) with a reader's line part (06.75–06.79). `Err` when a JSON report
/// cannot be read.
pub fn read_items(
    r: &LineRead,
    locating: Locating,
    text: &str,
    status: i32,
    ctx: &ReadContext<'_>,
) -> Result<Vec<Hit>, String> {
    let read = ItemRead { r, locating, status: status.to_string(), ctx, prefixes: ctx.prefixes() };
    match (r.format, &r.json) {
        (Format::Json, None) => Ok(Vec::new()),
        (Format::Json, Some(spec)) => read.json(spec, text),
        _ => Ok(read.lines(text)),
    }
}

type Fields = BTreeMap<String, String>;

/// One read of a text with a reader's line part.
struct ItemRead<'a> {
    r: &'a LineRead,
    locating: Locating,
    status: String,
    ctx: &'a ReadContext<'a>,
    prefixes: Vec<(String, bool)>,
}

impl ItemRead<'_> {
    fn hit(&self, fields: Fields, p: Option<&LinePattern>) -> Option<Hit> {
        make_hit(self.r, self.locating, self.ctx, fields, p)
    }

    /// The path made the repository's, and the run's status added.
    fn finish(&self, fields: &mut Fields) {
        if let Some(path) = fields.get("path").cloned() {
            fields.insert("path".to_owned(), self.ctx.repo_path(&self.prefixes, &path));
        }
        fields.insert("status".to_owned(), self.status.clone());
    }

    /// A JSON report's items, each matched against the line patterns when there are some.
    fn json(&self, spec: &json::JsonRead, text: &str) -> Result<Vec<Hit>, String> {
        let doc = json::document(text, &spec.items)?;
        let clean = |v: &str| self.ctx.clean(&self.prefixes, v);
        let line_of = |p: &str, needle: &str| line_quoting(self.ctx.root, p, needle);
        let hits = json::items(&doc, spec, &clean, &line_of).into_iter().filter_map(|item| {
            let mut fields = item.fields;
            self.finish(&mut fields);
            let (fields, p) = if self.r.lines.is_empty() { (fields, None) } else { matched(&self.r.lines, fields)? };
            let mut h = self.hit(fields, p)?;
            h.line = h.line.filter(|&l| l != 0);
            h.lists = item.lists;
            Some(h)
        });
        Ok(hits.collect())
    }

    /// The output's lines: a `start` line opens a finding that `adds` lines add to, up to the next `start` or an
    /// `end`; a `finding` line is one.
    fn lines(&self, text: &str) -> Vec<Hit> {
        let mut hits = Vec::new();
        let mut pending: Option<(Fields, &LinePattern)> = None;
        for raw in text.lines().filter(|raw| !self.ctx.diagnostics.is_some_and(|d| d.is_summary(raw))) {
            let Some((mut fields, subject)) = self.subject(raw) else { continue };
            let Some((p, got)) =
                self.r.lines.iter().find_map(|p| fields_of(p.pattern.regex(), &subject).map(|f| (p, f)))
            else {
                if self.locating.unmatched && !raw.trim().is_empty() {
                    hits.push(Hit::whole(self.ctx.clean(&self.prefixes, raw)));
                }
                continue;
            };
            fields.extend(got);
            self.line_fields(&mut fields, p);
            if matches!(p.role, LineRole::Start | LineRole::End) {
                hits.extend(pending.take().and_then(|(f, pp)| self.hit(f, Some(pp))));
            }
            match p.role {
                LineRole::Start => pending = Some((fields, p)),
                LineRole::Adds => {
                    if let Some((pf, _)) = pending.as_mut() {
                        add_missing(pf, fields);
                    }
                }
                LineRole::Finding => hits.extend(self.hit(fields, Some(p))),
                LineRole::End => {}
            }
        }
        hits.extend(pending.and_then(|(f, pp)| self.hit(f, Some(pp))));
        hits
    }

    /// The fields a line starts with, and the text its patterns match: an annotation's fields and message, or no
    /// field and the line; `None` for a line that is no annotation where annotations are read.
    fn subject(&self, raw: &str) -> Option<(Fields, String)> {
        if self.r.format != Format::Annotations {
            return Some((Fields::new(), raw.to_owned()));
        }
        let fields = annotation(raw)?;
        let message = fields.get("message").cloned().unwrap_or_default();
        Some((fields, message))
    }

    /// A matched line's fields: its pattern's `sets` rendered, the values cleaned, the path the repository's.
    fn line_fields(&self, fields: &mut Fields, p: &LinePattern) {
        let sets: Vec<(String, String)> =
            p.sets.iter().map(|(k, t)| (k.clone(), forge_core::template::render(t, plain(fields)))).collect();
        fields.extend(sets);
        for (_, v) in fields.iter_mut().filter(|(k, _)| *k != "path") {
            *v = self.ctx.clean(&self.prefixes, v);
        }
        self.finish(fields);
    }
}

/// Adds to `to` the fields of `from` it lacks.
fn add_missing(to: &mut Fields, from: Fields) {
    for (k, v) in from {
        to.entry(k).or_insert(v);
    }
}

/// A JSON item's patterns (06.76): each `adds` pattern matching its `on` text adds the fields it lacks; the first
/// other pattern that matches gives the finding.
fn matched(patterns: &[LinePattern], mut fields: Fields) -> Option<(Fields, Option<&LinePattern>)> {
    for p in patterns {
        let on = forge_core::template::render(p.on.as_deref().unwrap_or("{message}"), plain(&fields));
        let Some(mut got) = fields_of(p.pattern.regex(), &on) else {
            continue;
        };
        let mut both = fields.clone();
        both.extend(got.clone());
        for (k, t) in &p.sets {
            got.insert(k.clone(), forge_core::template::render(t, plain(&both)));
        }
        if p.role == LineRole::Adds {
            add_missing(&mut fields, got);
            continue;
        }
        fields.extend(got);
        return Some((fields, Some(p)));
    }
    None
}

/// The hit of a finding's fields, read with the pattern `p`; `None` when the reader's `severity` gives none.
fn make_hit(
    r: &LineRead,
    locating: Locating,
    ctx: &ReadContext<'_>,
    mut fields: Fields,
    p: Option<&LinePattern>,
) -> Option<Hit> {
    let severity = match &r.severity {
        Some(sev) => sev.of(fields.get(&sev.field).map_or("", String::as_str))?,
        None => Severity::Error,
    };
    let number = |fields: &Fields, k: &str| fields.get(k).and_then(|v| v.parse::<u32>().ok());
    for k in ["line", "column"].into_iter().filter(|_| locating.zero_based) {
        if let Some(n) = number(&fields, k) {
            fields.insert(k.to_owned(), (n + 1).to_string());
        }
    }
    let on_file = ctx.file.filter(|_| locating.on_file).map(str::to_owned);
    let path = fields.get("path").filter(|p| !p.is_empty()).cloned().or(on_file);
    let line = path.as_ref().and_then(|_| number(&fields, "line"));
    let column = line.and_then(|_| number(&fields, "column"));
    let message = ctx.render(p.and_then(|p| p.says.as_deref()).unwrap_or("{message}"), &fields);
    let message = match ctx.dir.filter(|d| !d.is_empty()) {
        Some(d) if path.is_none() => format!("{d}: {message}"),
        _ => message,
    };
    Some(Hit {
        path,
        line,
        column,
        code: fields.get("code").filter(|c| !c.is_empty()).cloned(),
        message,
        severity,
        fields,
        lists: BTreeMap::new(),
        once: if p.is_some_and(|p| p.once) { Once::First } else { Once::Each },
    })
}

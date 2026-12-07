//! `alembic-fk-index`: in each revision's `upgrade()`, a column that gets a foreign key also leads an index
//! (`op.create_index`, `sa.Index`, a primary key or unique constraint, `CREATE INDEX`; `index=True`, `unique=True`
//! or `primary_key=True` on the column). The rule's `when.facts` leaves MySQL out, which indexes them itself.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution};

use super::targets;
use crate::support::text::line_no;
use crate::support::{Answer, Call, regex};

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    for f in targets(call)? {
        let Some(text) = call.read(&f)? else { continue };
        let Some((body, first)) = function_body(&text, "upgrade") else {
            continue;
        };
        for (col, line) in unindexed(&body, first) {
            found.push(call.at_line(
                &f,
                line,
                format!(
                    "foreign key column \"{col}\" gets no index that leads with it in this revision; PostgreSQL and SQLite do not index referencing columns, so joins on it and deletes of the referenced rows scan the table. If it is queried or the parent rows are deleted, add op.create_index(..., [\"{col}\"]) (index=True on the model mapped_column, then autogenerate); otherwise say why not."
                ),
            ));
        }
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The foreign key columns of a body (its lines, the first being line index `first`, from 0) that no index leads
/// with, with the line of their foreign key.
fn unindexed(body: &[String], first: usize) -> Vec<(String, u32)> {
    let s: String = body.iter().flat_map(|l| [l.as_str(), "\n"]).collect();
    let line_of = |p: usize| line_no(first + s[..p].matches('\n').count());
    let call = regex!(
        r"(?:^|[^A-Za-z0-9_])(Column|ForeignKeyConstraint|create_foreign_key|create_index|PrimaryKeyConstraint|UniqueConstraint|Index)\("
    );
    let mut cols = Columns::default();
    let mut off = 0;
    while let Some(c) = call.captures(&s[off..]) {
        let po = off + c.get(0).map_or(0, |m| m.end()) - 1;
        let pc = close_of(s.as_bytes(), po);
        cols.read(&c[1], &s[po + 1..pc.max(po + 1)], line_of(po));
        off = po + 1;
    }
    cols.covered.extend(sql_indexed(&s));
    let Columns { mut fk, covered } = cols;
    fk.retain(|(col, _)| !covered.contains(col));
    fk
}

/// The foreign key columns met, with the line of their foreign key, and the columns an index leads with.
#[derive(Default)]
struct Columns {
    fk: Vec<(String, u32)>,
    covered: BTreeSet<String>,
}

impl Columns {
    fn foreign_key(&mut self, col: String, line: u32) {
        if !col.is_empty() && !self.fk.iter().any(|(c, _)| *c == col) {
            self.fk.push((col, line));
        }
    }

    /// What one call `name(args)`, at `line`, says.
    fn read(&mut self, name: &str, args: &str, line: u32) {
        let lower = |v: Vec<String>| v.into_iter().map(|c| c.to_lowercase());
        let first = |t: &str| strings(t, Strings::First).pop().unwrap_or_default().to_lowercase();
        match name {
            "Column" if regex!(r#"^[ \t\n]*["']"#).is_match(args) => {
                let col = first(args);
                if regex!(r"(?:^|[^A-Za-z0-9_])ForeignKey\(").is_match(args) {
                    self.foreign_key(col.clone(), line);
                }
                if regex!(r"(index|primary_key|unique)[ \t]*=[ \t]*True").is_match(args) {
                    self.covered.insert(col);
                }
            }
            "Column" => {}
            "ForeignKeyConstraint" | "create_foreign_key" => self.foreign_key(first(first_list(args)), line),
            "create_index" => self.covered.extend(lower(strings(first_list(args), Strings::First))),
            "Index" => self.covered.extend(lower(strings(args, Strings::All)).nth(1)),
            _ => self.covered.extend(lower(strings(args, Strings::First))),
        }
    }
}

/// The columns `CREATE INDEX` statements of `s` lead with, lowercase.
fn sql_indexed(s: &str) -> Vec<String> {
    let upper = s.to_uppercase();
    let lead = |rest: &str| -> String {
        let name = |c: &char| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_' || *c == '"';
        rest.chars().take_while(name).filter(|c| *c != '"').collect::<String>().to_lowercase()
    };
    regex!(r"CREATE[ \t\n]+(?:UNIQUE[ \t\n]+)?INDEX[^(]*\([ \t\n]*")
        .find_iter(&upper)
        .map(|m| lead(&upper[m.end()..]))
        .collect()
}

/// Which quoted strings [`strings`] gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strings {
    /// The first only.
    First,
    /// Every one.
    All,
}

/// The quoted strings of `t`.
fn strings(t: &str, which: Strings) -> Vec<String> {
    let mut v: Vec<String> = regex!(r#"["']([^"']*)["']"#).captures_iter(t).map(|c| c[1].to_owned()).collect();
    if which == Strings::First {
        v.truncate(1);
    }
    v
}

/// The position of the bracket closing the one at `p` (strings skipped); the end otherwise.
fn close_of(s: &[u8], p: usize) -> usize {
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = p;
    while i < s.len() {
        let c = s[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 1;
            } else if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => quote = Some(c),
            b'(' | b'[' => depth += 1,
            b')' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    s.len().saturating_sub(1)
}

/// The first `[...]` of `t`.
fn first_list(t: &str) -> &str {
    let Some(p) = t.find('[') else { return "" };
    let rest = &t[p..];
    let end = close_of(rest.as_bytes(), 0);
    &rest[..=end.min(rest.len() - 1)]
}

/// The body of `def <name>(...)` at the top level: its lines (comment lines blanked) and the index (from 0) of the
/// first.
fn function_body(text: &str, name: &str) -> Option<(Vec<String>, usize)> {
    let mut lines = text.lines().enumerate();
    let head = |l: &str| {
        l.strip_prefix("def")
            .filter(|r| r.starts_with([' ', '\t']))
            .is_some_and(|r| r.trim_start().strip_prefix(name).is_some_and(|r| r.trim_start().starts_with('(')))
    };
    let first = lines.find(|(_, l)| head(l))?.0 + 1;
    let mut body = Vec::new();
    for (_, raw) in lines {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if regex!(r"^[^ \t#]").is_match(line) {
            break;
        }
        body.push(if regex!(r"^[ \t]*#").is_match(line) { String::new() } else { line.to_owned() });
    }
    Some((body, first))
}

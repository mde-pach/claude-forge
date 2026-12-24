//! A rule's `grep` enforcement (spec 04.30–04.42): each pattern compiled, a table's once for each record its entry
//! selects.

use std::collections::BTreeMap;

use forge_core::pattern::escape;
use forge_core::template::{Hole, Template};
use serde_json::Value;

use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::grep::{Grep, GrepPattern, RecordSyntax, Records, Row, SaysHole, Unless};
use crate::model::values::Pattern;
use crate::wire::rule as wr;

/// What a table's pattern holds (04.33): `{key}`, the record's key, and `{<field>}`, a field of it.
#[derive(Debug, PartialEq, Eq)]
enum RowHole {
    Key,
    Field(String),
}

impl Hole for RowHole {
    fn parse(name: &str) -> Result<RowHole, String> {
        Ok(if name == "key" { RowHole::Key } else { RowHole::Field(name.to_owned()) })
    }

    /// A quantifier (`{6}`, `{2,}`) or what an escape names (`\p{L}`, `\k{name}`).
    fn is_text(before: &str, name: &str) -> bool {
        name.chars().all(|c| c.is_ascii_digit() || c == ',')
            || [r"\p", r"\P", r"\x", r"\u", r"\U", r"\k"].iter().any(|escape| before.ends_with(escape))
    }
}

/// A table's records, by key.
type Table = BTreeMap<String, Value>;

/// A `grep` enforcement: its patterns compile (a table's once rendered); `records` reads its record syntax from the
/// data of that name.
pub(super) fn grep(g: &wr::Grep, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Grep {
    let entries = g.patterns.as_deref().unwrap_or_default();
    if g.pattern.is_some() && g.patterns.is_some() {
        ctx.issues.error(file, p.clone(), "a grep gives pattern or patterns, not both (04.41)");
    }
    if g.table.is_some() && g.records.is_some() {
        ctx.issues.error(file, p.clone(), "a grep gives table or records, not both (04.33)");
    }
    if g.pattern.is_none() && entries.is_empty() && g.table.is_none() && g.records.is_none() {
        ctx.issues.error(file, p.clone(), "a grep enforcement gives pattern, patterns, table or records");
    }
    let table = g.table.as_deref().and_then(|t| ctx.data_name(t, file, ptr(&p, "table")));
    let table = table.map(|name| ctx.names.data[&name].clone());
    let records = g.records.as_deref().and_then(|r| records(r, g, &p, file, ctx));
    let ignore_case = g.ignore_case == Some(true);
    let mut patterns = Vec::new();
    if let Some(source) = &g.pattern {
        let at = At { p: p.clone(), file, ignore_case, table: table.as_ref(), keyed: false };
        let pattern = at.no_placeholder(source).and_then(|()| at.compile(source));
        match pattern {
            Ok(pattern) => patterns.push(GrepPattern { pattern, says: None, row: Row::default(), unless: None }),
            Err((field, why)) => ctx.issues.error(file, ptr(&p, field), why),
        }
    }
    for (i, entry) in entries.iter().enumerate() {
        let p = ptr(&ptr(&p, "patterns"), i);
        let at = At { p, file, ignore_case, table: table.as_ref(), keyed: g.records.is_some() };
        // a table that is not loaded is said where it is named
        if g.table.is_some() && table.is_none() {
            continue;
        }
        match at.entry(entry) {
            Ok(of_entry) => patterns.extend(of_entry),
            Err((field, why)) => ctx.issues.error(at.file, ptr(&at.p, field), why),
        }
    }
    Grep { mode: g.mode.unwrap_or_default(), patterns, prose: g.prose.is_some(), records }
}

/// The logical records a `records` grep reads.
fn records(name: &str, g: &wr::Grep, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Records> {
    let data = ctx.data_name(name, file, ptr(p, "records"))?;
    let syntax = RecordSyntax::of(&ctx.names.data[&data]);
    let syntax = syntax.map_err(|e| ctx.issues.error(file, ptr(p, "records"), e)).ok()?;
    let key = g.key.clone().unwrap_or_default();
    Some(Records { syntax, key, after: g.after.clone(), installs: g.installs.clone() })
}

/// The field of a `patterns` entry that is refused, and why.
type Refused = (&'static str, String);

/// Where a pattern is written, and what it reads.
struct At<'a> {
    p: String,
    file: &'a FileRef,
    ignore_case: bool,
    table: Option<&'a Table>,
    /// Whether it reads logical records, each with its key.
    keyed: bool,
}

impl At<'_> {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn compile(&self, source: &str) -> Result<Pattern, Refused> {
        let compiled = if self.ignore_case { Pattern::ignoring_case(source) } else { Pattern::new(source) };
        compiled.map_err(|e| ("pattern", e.to_string()))
    }

    /// 04.37: a pattern beside a table that is written for no record names no placeholder.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn no_placeholder(&self, source: &str) -> Result<(), Refused> {
        let Some(_) = self.table else { return Ok(()) };
        let template = Template::<RowHole>::parse(source).map_err(|e| ("pattern", e.to_string()))?;
        match template.holes().next() {
            None => Ok(()),
            Some(hole) => {
                let name = if let RowHole::Field(f) = hole { f } else { "key" };
                Err(("pattern", format!("{{{name}}}: a pattern without rows names no placeholder (04.37)")))
            }
        }
    }

    /// An entry's patterns: one as it is written, or with `rows` one per record they select.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn entry(&self, entry: &wr::GrepPattern) -> Result<Vec<GrepPattern>, Refused> {
        let says = entry.says.as_deref().map(Template::<SaysHole>::parse).transpose();
        let says = says.map_err(|e| ("says", e.to_string()))?;
        if entry.unless.is_some() && self.table.is_none() {
            return Err((
                "unless",
                "unless reads the records of a table, which the grep does not name (04.36)".to_owned(),
            ));
        }
        let unless = entry.unless.as_ref().map(|u| Unless {
            group: usize::try_from(u.group).unwrap_or(usize::MAX),
            values: self
                .table
                .map(|t| selected(t, u.rows.as_ref()).map(|(k, _)| k.clone()).collect())
                .unwrap_or_default(),
        });
        let checked = |pattern: Pattern, row: Row| {
            let groups = pattern.group_count();
            if let Some(u) = unless.as_ref().filter(|u| u.group > groups) {
                return Err(("unless", format!("the pattern has no group {} (04.36)", u.group)));
            }
            for hole in says.iter().flat_map(Template::holes) {
                self.said(hole, &row, groups, entry.rows.is_some())?;
            }
            Ok(GrepPattern { pattern, says: says.clone(), row, unless: unless.clone() })
        };
        let Some(rows) = &entry.rows else {
            self.no_placeholder(&entry.pattern)?;
            return Ok(vec![checked(self.compile(&entry.pattern)?, Row::default())?]);
        };
        let Some(table) = self.table else {
            return Err(("rows", "rows selects the records of a table (04.34)".to_owned()));
        };
        let template = Template::<RowHole>::parse(&entry.pattern).map_err(|e| ("pattern", e.to_string()))?;
        // a field no record has is an error whichever records are selected
        let fields = says.iter().flat_map(Template::holes).filter_map(|h| match h {
            SaysHole::Field(f) => Some(("says", f)),
            SaysHole::Key | SaysHole::Group(_) => None,
        });
        let named =
            template.holes().filter_map(|h| if let RowHole::Field(f) = h { Some(("pattern", f)) } else { None });
        for (field, name) in fields.chain(named) {
            if !table.values().any(|r| r.get(name).is_some()) {
                return Err((field, format!("{{{name}}}: no record has the field {name} (04.37)")));
            }
        }
        selected(table, Some(rows))
            .map(|(key, record)| {
                let fields = record.as_object().into_iter().flatten();
                let fields = fields.filter_map(|(k, v)| Some((k.clone(), scalar(v)?))).collect();
                let row = Row { key: key.clone(), fields };
                let source = template.try_fill(|hole| match hole {
                    RowHole::Key => Ok(escape(&row.key).into()),
                    RowHole::Field(f) => match row.fields.get(f) {
                        Some(v) => Ok(escape(v).into()),
                        None => Err(("pattern", unvalued(f, key))),
                    },
                })?;
                checked(self.compile(&source)?, row)
            })
            .collect()
    }

    /// 04.35, 04.37: what a message names, there: a group of the pattern, the record's key or field.
    fn said(&self, hole: &SaysHole, row: &Row, groups: usize, of_row: bool) -> Result<(), Refused> {
        let why = match hole {
            SaysHole::Group(n) if *n > groups => format!("{{{n}}}: the pattern has no group {n} (04.35)"),
            SaysHole::Key if !of_row && !self.keyed => "{key}: an entry without rows has no record (04.37)".to_owned(),
            SaysHole::Field(f) if !of_row => format!("{{{f}}}: an entry without rows has no record (04.37)"),
            SaysHole::Field(f) if !row.fields.contains_key(f) => unvalued(f, &row.key),
            SaysHole::Key | SaysHole::Group(_) | SaysHole::Field(_) => return Ok(()),
        };
        Err(("says", why))
    }
}

/// The refusal of a field a selected record gives no value.
fn unvalued(field: &str, key: &str) -> String {
    format!("{{{field}}}: the record {key} its rows select gives no text or number at {field} (04.33)")
}

/// The records of `table` whose fields pass every test of `rows` (04.34); every one without `rows`.
fn selected<'t>(table: &'t Table, rows: Option<&wr::Rows>) -> impl Iterator<Item = (&'t String, &'t Value)> {
    table.iter().filter(move |(_, record)| {
        rows.into_iter().flatten().all(|(field, test)| {
            let v = record.get(field).unwrap_or(&Value::Null);
            match test {
                wr::RowTest::Present(p) => p.present != v.is_null(),
                wr::RowTest::OneOf(items) => items.contains(v),
                wr::RowTest::Equals(other) => other == v,
            }
        })
    })
}

/// A field's value as a pattern or a message holds it.
fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(_) | Value::Number(_) | Value::Bool(_) => Some(forge_core::keypath::text(v)),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

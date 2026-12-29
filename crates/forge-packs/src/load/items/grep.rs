//! A rule's `grep` (spec 04.30–04.40): its pattern compiled, one that names a field of a table once for each row its entry
//! selects; or the installs of a file's commands.

use std::collections::BTreeMap;

use forge_core::pattern::escape;
use forge_core::template::{Hole, Template};
use serde_json::Value;

use super::compile::{Compile, optional};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::grep::{
    Grep, GrepPattern, InstallHole, InstallKind, LooksFor, RecordSyntax, Records, Row, SaysHole, UnlessKey,
};
use crate::model::values::Pattern;
use crate::wire::rule as wr;

/// What a table's pattern holds (04.33): `{key}`, the row's key, and `{<field>}`, a field of it.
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

/// A table's rows, by key.
type Table = BTreeMap<String, Value>;

/// The `grep` written at `p`.
pub(super) fn grep(w: &wr::Grep, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Grep> {
    let mut c = Compile { file, ctx };
    let of = c.entry_files(&w.entry, &[], p);
    let records = optional(w.records.as_ref(), |name| c.records(name, w, p));
    let looks_for = match (&w.grep, w.installs) {
        (Some(source), _) => c.patterns(source, w, p).map(LooksFor::Patterns),
        (None, Some(kind)) => c.installs(kind, w.entry.says.as_deref(), p),
        (None, None) => c.refused(p, "one of grep and installs is written"),
    };
    Some(Grep { of: of?, mode: w.mode, looks_for: looks_for?, records: records? })
}

/// The field of the entry that is refused, and why.
type Refused = (&'static str, String);

impl Compile<'_, '_> {
    /// The logical records the entry reads, in the syntax of the data `name`.
    fn records(&mut self, name: &str, w: &wr::Grep, p: &str) -> Option<Records> {
        let at = ptr(p, "records");
        let data = self.ctx.data_name(name, self.file, at.clone())?;
        let syntax = match RecordSyntax::of(&self.ctx.names.data[&data]) {
            Ok(syntax) => syntax,
            Err(why) => return self.refused(at, why),
        };
        if w.installs.is_some() && syntax.commands.is_none() {
            return self.refused(at, format!("{name} says no key whose records are commands (04.38)"));
        }
        let after = match w.after.as_deref().map(compiled).transpose() {
            Ok(after) => after,
            Err(why) => return self.refused(ptr(p, "after"), why),
        };
        Some(Records { syntax, after })
    }

    fn installs(&mut self, kind: InstallKind, says: Option<&str>, p: &str) -> Option<LooksFor> {
        let says = optional(says, |text| self.template::<InstallHole>(text, ptr(p, "says")))?;
        let locked = says.iter().flat_map(Template::holes).any(|hole| *hole == InstallHole::Locked);
        if locked && kind != InstallKind::Unlocked {
            return self.refused(
                ptr(p, "says"),
                "{locked} is the form that keeps to the lock file: only installs: unlocked has it (04.40)",
            );
        }
        Some(LooksFor::Installs(kind, says))
    }

    fn patterns(&mut self, source: &str, w: &wr::Grep, p: &str) -> Option<Vec<GrepPattern>> {
        let table = optional(w.table.as_ref(), |name| self.ctx.data_name(name, self.file, ptr(p, "table")))?;
        let table = table.map(|name| &self.ctx.names.data[&name]);
        let read = Entry { w, table }.patterns(source);
        read.map_err(|(field, why)| self.refused::<()>(ptr(p, field), why)).ok()
    }
}

#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn compiled(source: &str) -> Result<Pattern, String> {
    Pattern::new(source).map_err(|e| e.to_string())
}

/// An entry with a pattern, and the table it names.
struct Entry<'a> {
    w: &'a wr::Grep,
    table: Option<&'a Table>,
}

impl Entry<'_> {
    /// Its pattern as it is written, or once for each row it selects when it names a field of one.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn patterns(&self, source: &str) -> Result<Vec<GrepPattern>, Refused> {
        let says = self.w.entry.says.as_deref().map(Template::<SaysHole>::parse).transpose();
        let says = says.map_err(|e| ("says", e.to_string()))?;
        if self.w.mode.is_some() && says.iter().flat_map(Template::holes).next().is_some() {
            return Err(("says", "the message of matches that are counted names none of them (04.25)".to_owned()));
        }
        let Some((table, template)) = self.of_rows(source)? else {
            if self.w.rows.is_some() {
                return Err(("rows", "the pattern names no {key} and no {<field>} of a row (04.34)".to_owned()));
            }
            return Ok(vec![self.pattern(source, says, None)?]);
        };
        let said = says.iter().flat_map(Template::holes).filter_map(|h| match h {
            SaysHole::Field(f) => Some(f),
            SaysHole::Key | SaysHole::Group(_) => None,
        });
        let said: Vec<&String> = said.collect();
        // a field no row has is an error whichever rows are selected
        let named = template.holes().filter_map(|h| if let RowHole::Field(f) = h { Some(("grep", f)) } else { None });
        let mut fields = said.iter().map(|f| ("says", *f)).chain(named);
        if let Some((field, name)) = fields.find(|(_, name)| !table.values().any(|row| row.get(name).is_some())) {
            return Err((field, format!("{{{name}}}: no row has the field {name} (04.37)")));
        }
        let rows = table.iter().filter(|(_, row)| self.selects(row)).map(|(key, row)| Row::of(key, row));
        let rows = rows.filter(|row| said.iter().all(|field| row.fields.contains_key(*field)));
        let of_row = |row: Row| {
            let source = template.try_fill(|hole| row.text_at(hole).map(|text| escape(text).into()))?;
            self.pattern(&source, says.clone(), Some(row))
        };
        rows.map(of_row).collect()
    }

    /// The table and the pattern to fill with each of its rows, when the pattern names something of one.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn of_rows(&self, source: &str) -> Result<Option<(&Table, Template<RowHole>)>, Refused> {
        let Some(table) = self.table else { return Ok(None) };
        let template = Template::<RowHole>::parse(source).map_err(|e| ("grep", e.to_string()))?;
        let of_row = template.holes().next().is_some();
        Ok(of_row.then_some((table, template)))
    }

    /// Whether the entry selects `row`: each field of `rows` is what it says there (04.34).
    fn selects(&self, row: &Value) -> bool {
        let tests = self.w.rows.iter().flatten();
        tests.into_iter().all(|(field, value)| value.is(row.get(field).unwrap_or(&Value::Null)))
    }

    /// `source`, compiled for `row`: `says` and `unless_key` name what it has (04.35–04.37).
    fn pattern(
        &self,
        source: &str,
        says: Option<Template<SaysHole>>,
        row: Option<Row>,
    ) -> Result<GrepPattern, Refused> {
        let pattern = compiled(source).map_err(|why| ("grep", why))?;
        // counted where asked: it compiles the pattern, which else waits for its first match
        let groups = || pattern.group_count();
        for hole in says.iter().flat_map(Template::holes) {
            let why = match hole {
                SaysHole::Group(n) if *n > groups() => format!("{{{n}}}: the pattern has no group {n} (04.35)"),
                SaysHole::Key if row.is_none() => "{key}: the pattern names no field of a row (04.37)".to_owned(),
                SaysHole::Field(f) if row.is_none() => format!("{{{f}}}: the pattern names no field of a row (04.37)"),
                SaysHole::Key | SaysHole::Group(_) | SaysHole::Field(_) => continue,
            };
            return Err(("says", why));
        }
        let unless_key = match (self.w.unless_key, self.table) {
            (Some(group), Some(table)) => {
                let group = usize::try_from(group).unwrap_or(usize::MAX);
                if group > groups() {
                    return Err(("unless_key", format!("the pattern has no group {group} (04.36)")));
                }
                Some(UnlessKey { group, keys: table.keys().cloned().collect() })
            }
            _ => None,
        };
        Ok(GrepPattern { pattern, says, row: row.unwrap_or_default(), unless_key })
    }
}

impl Row {
    /// The row `key`: its fields a pattern or a message can hold.
    fn of(key: &str, row: &Value) -> Row {
        let text = |v: &Value| match v {
            Value::String(_) | Value::Number(_) | Value::Bool(_) => Some(forge_core::keypath::text(v)),
            Value::Null | Value::Array(_) | Value::Object(_) => None,
        };
        let fields = row.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), text(v)?)));
        Row { key: key.to_owned(), fields: fields.collect() }
    }

    /// The text a pattern's `hole` stands for.
    fn text_at(&self, hole: &RowHole) -> Result<&str, Refused> {
        let field = match hole {
            RowHole::Key => return Ok(&self.key),
            RowHole::Field(field) => field,
        };
        let text = self.fields.get(field).map(String::as_str);
        text.ok_or_else(|| {
            ("grep", format!("{{{field}}}: the row {} has no text or number at {field} (04.33)", self.key))
        })
    }
}

//! `alembic-fk-index`: in each revision's `upgrade()`, a column that gets a foreign key also leads an index
//! (`op.create_index`, `sa.Index`, a primary key or unique constraint, `CREATE INDEX`; `index=True`, `unique=True`
//! or `primary_key=True` on the column). The rule's `when.facts` leaves MySQL out, which indexes them itself.

use std::collections::BTreeSet;

use forge_sdk::action::{ActionResponse, Attribution};

use super::targets;
use crate::support::pyast::{self, Args, N, args, body, elements, is_def, last_name, line, name_of, string};
use crate::support::{Answer, Call, regex};

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    for f in targets(call)? {
        let Some(module) = call.read(&f)?.and_then(|t| pyast::parse(&t)) else { continue };
        for (col, line) in unindexed(&module.root()) {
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

/// The foreign key columns of a revision's `upgrade()` that no index leads with, with the line of their foreign key.
fn unindexed(module: &N) -> Vec<(String, u32)> {
    let mut cols = Columns::default();
    for upgrade in body(module).iter().filter(|st| is_def(st) && name_of(st) == "upgrade") {
        for node in upgrade.dfs() {
            if node.kind() == "call" {
                cols.read(&node);
            }
            cols.covered.extend(string(&node).iter().flat_map(|sql| sql_indexed(sql)));
        }
    }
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
    fn foreign_key(&mut self, col: Option<String>, line: u32) {
        if let Some(col) = col.filter(|col| !self.fk.iter().any(|(c, _)| c == col)) {
            self.fk.push((col, line));
        }
    }

    /// What one call says.
    fn read(&mut self, call: &N) {
        let name = call.field("function").map(|f| last_name(&f)).unwrap_or_default();
        let a = args(call);
        match name.as_str() {
            "Column" => {
                let Some(col) = a.pos.first().and_then(column) else { return };
                if a.pos.iter().any(|p| p.kind() == "call" && last_name(p) == "ForeignKey") {
                    self.foreign_key(Some(col.clone()), line(call));
                }
                let on = |(k, v): &(String, N)| {
                    matches!(k.as_str(), "index" | "primary_key" | "unique") && v.text() == "True"
                };
                if a.kw.iter().any(on) {
                    self.covered.insert(col);
                }
            }
            "ForeignKeyConstraint" => self.foreign_key(leading(&a, 0, "columns"), line(call)),
            // op.create_foreign_key(name, source, referent, local_cols, remote_cols); a batch operation's leaves
            // `source` out
            "create_foreign_key" => {
                let local = a
                    .pos
                    .iter()
                    .find(|p| elements(p).is_some())
                    .and_then(first)
                    .or_else(|| a.kw.iter().find(|(k, _)| k == "local_cols").and_then(|(_, v)| first(v)));
                self.foreign_key(local, line(call));
            }
            // op.create_index(name, table, columns); a batch operation's leaves `table` out
            "create_index" => {
                let listed = a.pos.iter().find(|p| elements(p).is_some()).and_then(first);
                self.covered.extend(listed.or_else(|| leading(&a, 2, "columns")));
            }
            // Index(name, *columns), PrimaryKeyConstraint(*columns), UniqueConstraint(*columns)
            "Index" => self.covered.extend(a.pos.get(1).and_then(column)),
            "PrimaryKeyConstraint" | "UniqueConstraint" => self.covered.extend(a.pos.first().and_then(column)),
            // op.create_primary_key(name, table, columns), op.create_unique_constraint(name, table, columns)
            "create_primary_key" | "create_unique_constraint" => self.covered.extend(leading(&a, 2, "columns")),
            _ => {}
        }
    }
}

/// A column's name as written in a string, compared in lower case.
fn column(n: &N) -> Option<String> {
    string(n).map(|c| c.to_lowercase())
}

/// The first column of a list of names.
fn first(list: &N) -> Option<String> {
    elements(list)?.first().and_then(column)
}

/// The first column of the list a call takes as its argument `at`, or `keyword`.
fn leading(a: &Args<'_>, at: usize, keyword: &str) -> Option<String> {
    a.pos.get(at).or_else(|| a.kw.iter().find(|(k, _)| k == keyword).map(|(_, v)| v)).and_then(first)
}

/// The columns the `CREATE INDEX` statements of a string lead with, in lower case.
fn sql_indexed(sql: &str) -> Vec<String> {
    regex!(r#"(?i)\bCREATE\s+(?:UNIQUE\s+)?INDEX\b[^(]*\(\s*"?([A-Za-z0-9_]+)"#)
        .captures_iter(sql)
        .map(|c| c[1].to_lowercase())
        .collect()
}

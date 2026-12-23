//! `prisma-drops` (pack `typescript/prisma`): each `DROP COLUMN` or `DROP TABLE` of the run's Prisma migrations.
//! Every `migration.sql` (the role `prisma-migration-sql`, in path order) is read to follow the tables' columns, so a
//! SQLite table redefinition (`CREATE TABLE "new_X"`, `DROP TABLE "X"`, `ALTER TABLE "new_X" RENAME TO "X"`) is a
//! drop only of the columns `"new_X"` lacks. A redefined table that no earlier migration creates is not reported.
//! Accepting a drop is `forge.yaml`'s `accept`, not this code's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use forge_core::lines::number;
use forge_core::pattern::Pattern;
use forge_sdk::action::{ActionResponse, Attribution, Candidate};

use crate::support::{Answer, Call, regex};

/// The role of the migrations' SQL files.
const MIGRATION_SQL: &str = "prisma-migration-sql";

/// A table's columns: upper-cased for comparison, as written for messages.
type Cols = Vec<(String, String)>;

/// Whether a migration's drops are reported or only followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// One of the run's files: its drops are reported.
    Reported,
    /// An earlier migration: read for the tables' columns only.
    History,
}

/// A table dropped for a redefinition still to come.
struct Dropped {
    cols: Cols,
    line: u32,
    text: String,
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let targets: HashSet<&str> = call.files().iter().map(String::as_str).collect();
    let mut history: BTreeSet<&str> = call.role(MIGRATION_SQL)?.iter().map(String::as_str).collect();
    history.extend(targets.iter().copied().filter(|f| !f.is_empty()));
    let mut reader = Reader { cols: HashMap::new(), found: Vec::new() };
    for f in history {
        let target = if targets.contains(f) { Target::Reported } else { Target::History };
        let text = call.read(f)?.unwrap_or_default();
        reader.file(call, f, target, &text);
    }
    Ok(ActionResponse::ran(reader.found, Attribution::ByFile))
}

/// The tables' columns so far, and the drops found.
struct Reader {
    cols: HashMap<String, Cols>,
    found: Vec<Candidate>,
}

/// One statement: where it starts, its first line as written, its whole text.
struct Statement {
    line: u32,
    first: String,
    text: String,
}

/// One migration file being read.
struct File<'f> {
    call: &'f Call<'f>,
    path: &'f str,
    target: Target,
    pending: BTreeMap<String, Dropped>,
}

impl File<'_> {
    fn report(&self, found: &mut Vec<Candidate>, line: u32, message: String) {
        if self.target == Target::Reported {
            found.push(self.call.at_line(self.path, line, message));
        }
    }
}

impl Reader {
    /// Reads one migration's statements.
    fn file(&mut self, call: &Call<'_>, path: &str, target: Target, text: &str) {
        let mut file = File { call, path, target, pending: BTreeMap::new() };
        for s in statements(text) {
            self.statement(&mut file, &s);
        }
        // a table dropped for a redefinition that never came: a plain drop
        for d in std::mem::take(&mut file.pending).values() {
            file.report(&mut self.found, d.line, d.text.clone());
        }
    }

    fn statement(&mut self, file: &mut File<'_>, s: &Statement) {
        let u = s.text.to_uppercase();
        if regex!(r"^[ \t]*CREATE[ \t]+TABLE").is_match(&u) {
            let t = name_after(&u, regex!(r"^[ \t]*CREATE[ \t]+TABLE[ \t]+(?:IF[ \t]+NOT[ \t]+EXISTS[ \t]+)?"));
            self.cols.insert(t, columns(&s.text));
        } else if regex!(r"^[ \t]*ALTER[ \t]+TABLE").is_match(&u) {
            self.alter(file, s, &u);
        } else if regex!(r"^[ \t]*DROP[ \t]+TABLE").is_match(&u) {
            let t = name_after(&u, regex!(r"^[ \t]*DROP[ \t]+TABLE[ \t]+(?:IF[ \t]+EXISTS[ \t]+)?"));
            let old = self.cols.remove(&t);
            // a redefinition renames "new_<t>" to <t> later in the same file (its old columns unknown without the
            // earlier migrations: not reported)
            if !self.cols.contains_key(&format!("NEW_{t}")) {
                file.report(&mut self.found, s.line, s.first.clone());
            } else if let Some(cols) = old {
                file.pending.insert(t, Dropped { cols, line: s.line, text: s.first.clone() });
            }
        }
    }

    fn alter(&mut self, file: &mut File<'_>, s: &Statement, u: &str) {
        let t = name_after(u, regex!(r"^[ \t]*ALTER[ \t]+TABLE[ \t]+(?:ONLY[ \t]+)?(?:IF[ \t]+EXISTS[ \t]+)?"));
        if regex!(r"RENAME[ \t]+TO[ \t]").is_match(u) {
            let n = name_after(u, regex!(r".*RENAME[ \t]+TO[ \t]+"));
            let now = self.cols.get(&t).cloned().unwrap_or_default();
            if let Some(d) = file.pending.remove(&n) {
                let gone: Vec<String> = d
                    .cols
                    .iter()
                    .filter(|(k, _)| !now.iter().any(|(c, _)| c == k))
                    .map(|(_, shown)| format!("\"{shown}\""))
                    .collect();
                if !gone.is_empty() {
                    file.report(
                        &mut self.found,
                        d.line,
                        format!("{} (redefinition drops column {})", d.text, gone.join(", ")),
                    );
                }
            }
            self.cols.insert(n, now);
            return;
        }
        let entry = self.cols.entry(t).or_default();
        if regex!(r"RENAME[ \t]+COLUMN").is_match(u) {
            let a = name_after(u, regex!(r".*RENAME[ \t]+COLUMN[ \t]+"));
            let b = name_after(u, regex!(r".*[ \t]TO[ \t]+"));
            entry.retain(|(k, _)| *k != a);
            entry.push((b.clone(), b));
            return;
        }
        for c in regex!(r#"ADD[ \t]+(?:COLUMN[ \t]+)?("[^"]+"|[A-Z_][A-Z0-9_]*)"#).captures_iter(u) {
            let Some(m) = c.get(1) else { continue };
            let k = unquote(m.as_str());
            if matches!(k.as_str(), "CONSTRAINT" | "PRIMARY" | "FOREIGN" | "UNIQUE" | "CHECK") {
                continue;
            }
            let shown = unquote(s.text.get(m.start()..m.end()).unwrap_or(m.as_str()));
            entry.push((k, shown));
        }
        for c in regex!(r#"DROP[ \t]+COLUMN[ \t]+(?:IF[ \t]+EXISTS[ \t]+)?("[^"]+"|[A-Z_][A-Z0-9_]*)"#).captures_iter(u)
        {
            let k = unquote(&c[1]);
            entry.retain(|(x, _)| *x != k);
        }
        if regex!(r"DROP[ \t]+COLUMN").is_match(u) {
            file.report(&mut self.found, s.line, s.first.to_owned());
        }
    }
}

/// The statements of a migration, comments left out.
fn statements(text: &str) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut stmt: Option<Statement> = None;
    let mut in_comment = false;
    for (i, raw) in text.lines().enumerate() {
        let Some(l) = code_of(raw, &mut in_comment) else { continue };
        if stmt.is_none() && l.trim().is_empty() {
            continue;
        }
        let s = stmt.get_or_insert_with(|| Statement {
            line: number(i),
            first: l.trim_start().to_owned(),
            text: String::new(),
        });
        s.text.push(' ');
        s.text.push_str(l);
        if l.contains(';') {
            out.extend(stmt.take());
        }
    }
    out
}

/// The part of a line outside comments; `None` for a line that is all comment. `in_comment`: in a `/* */` block.
fn code_of<'l>(raw: &'l str, in_comment: &mut bool) -> Option<&'l str> {
    let mut l = raw;
    if *in_comment {
        let p = l.find("*/")?;
        *in_comment = false;
        l = &l[p + 2..];
    }
    if regex!(r"^[ \t]*/\*").is_match(l) && !l.contains("*/") {
        *in_comment = true;
        return None;
    }
    (!regex!(r"^[ \t]*--").is_match(l)).then_some(l)
}

/// An identifier without its quotes, semicolons and spaces.
fn unquote(t: &str) -> String {
    t.chars().filter(|c| !matches!(c, '"' | ';' | '`') && !c.is_whitespace()).collect()
}

/// The name right after the part of `stmt` that `prefix` matches.
fn name_after(stmt: &str, prefix: &Pattern) -> String {
    let Some(m) = prefix.find(stmt) else {
        return String::new();
    };
    let rest = &stmt[m.end()..];
    let end = rest.find(|c: char| c.is_whitespace() || c == '(').unwrap_or(rest.len());
    unquote(&rest[..end])
}

/// The column names of a `CREATE TABLE` body: the first identifier of each top-level item.
fn columns(stmt: &str) -> Cols {
    let Some(p) = stmt.find('(') else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut item = String::new();
    let mut depth = 0usize;
    for c in stmt[p + 1..].chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                items.push(std::mem::take(&mut item));
                continue;
            }
            _ => {}
        }
        item.push(c);
    }
    items.push(item);
    items
        .iter()
        .filter_map(|it| {
            let t = it.trim_start();
            if regex!(r"^(?i:CONSTRAINT|PRIMARY|FOREIGN|UNIQUE|CHECK|KEY|INDEX)(?:[^A-Za-z_]|$)").is_match(t) {
                return None;
            }
            let name = unquote(regex!(r#"^("[^"]+"|`[^`]+`|[A-Za-z_][A-Za-z0-9_]*)"#).find(t)?.as_str());
            Some((name.to_uppercase(), name))
        })
        .collect()
}

//! Prisma's migrations (`sql.sh`): the columns and tables a migration drops, through Prisma's
//! SQLite table redefinitions.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use forge_core::Report;

use crate::support::data::Run;
use crate::support::util::re;

// ---- Prisma

/// A table's columns: upper-cased for comparison, as written for messages.
type Cols = Vec<(String, String)>;

fn unq(t: &str) -> String {
    t.chars()
        .filter(|c| !matches!(c, '"' | ';' | '`') && !c.is_whitespace())
        .collect()
}

/// The name right after the part of `stmt` that `prefix` (a regex) matches.
fn name_after(stmt: &str, prefix: &str) -> String {
    let p = re(prefix);
    let Some(m) = p.find(stmt) else {
        return String::new();
    };
    let rest = &stmt[m.end()..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '(')
        .unwrap_or(rest.len());
    unq(&rest[..end])
}

/// The column names of a CREATE TABLE body: the first identifier of each top-level item.
fn columns(stmt: &str) -> Cols {
    let Some(p) = stmt.find('(') else {
        return vec![];
    };
    let mut items = vec![];
    let mut item = String::new();
    let mut d = 0;
    for c in stmt[p + 1..].chars() {
        if c == '(' {
            d += 1;
        }
        if c == ')' {
            if d == 0 {
                break;
            }
            d -= 1;
        }
        if c == ',' && d == 0 {
            items.push(std::mem::take(&mut item));
            continue;
        }
        item.push(c);
    }
    items.push(item);
    items
        .iter()
        .filter_map(|it| {
            let t = it.trim_start();
            if re(r"^(?i:CONSTRAINT|PRIMARY|FOREIGN|UNIQUE|CHECK|KEY|INDEX)(?:[^A-Za-z_]|$)")
                .is_match(t)
            {
                return None;
            }
            let m = re(r#"^("[^"]+"|`[^`]+`|[A-Za-z_][A-Za-z0-9_]*)"#).find(t)?;
            let name = unq(m.as_str());
            Some((name.to_uppercase(), name))
        })
        .collect()
}

struct Dropped {
    cols: Cols,
    line: usize,
    text: String,
}

/// `forge_prisma_drops <file>...`: `<file>:<line>: <statement>` for each DROP COLUMN or DROP
/// TABLE in the given Prisma migrations. Every migration.sql of the role `prisma-migrations`
/// (sorted) is read to follow the
/// tables' columns, so a SQLite table redefinition (CREATE TABLE "new_X", DROP TABLE "X",
/// ALTER TABLE "new_X" RENAME TO "X") is a drop only of the columns "new_X" lacks. A redefined
/// table that no earlier migration creates is not reported.
pub fn prisma_drops(run: &Run<'_>, args: &[String]) -> Report {
    let targets: HashSet<&str> = args.iter().map(String::as_str).collect();
    // the migrations' SQL: each migration directory's migration.sql, where the role says
    let mut history: BTreeSet<String> = run
        .role_files("@prisma-migrations")
        .into_iter()
        .filter(|f| f.ends_with("/migration.sql"))
        .collect();
    history.extend(args.iter().filter(|a| !a.is_empty()).cloned());
    let mut out: Vec<String> = vec![];
    let mut cols: HashMap<String, Cols> = HashMap::new();
    for f in &history {
        let target = targets.contains(f.as_str());
        let mut pending: BTreeMap<String, Dropped> = BTreeMap::new();
        let text = run.read(f).unwrap_or_default();
        let mut stmt = String::new();
        let mut sline = 0;
        let mut first = String::new();
        let mut incomment = false;
        for (i, raw) in text.lines().enumerate() {
            let mut l = raw;
            if incomment {
                match l.find("*/") {
                    Some(p) => {
                        incomment = false;
                        l = &l[p + 2..];
                    }
                    None => continue,
                }
            }
            if re(r"^[ \t]*/\*").is_match(l) && !l.contains("*/") {
                incomment = true;
                continue;
            }
            if re(r"^[ \t]*--").is_match(l) {
                continue;
            }
            if stmt.is_empty() && l.trim().is_empty() {
                continue;
            }
            if stmt.is_empty() {
                sline = i + 1;
                first = l.trim_start().to_owned();
            }
            stmt.push(' ');
            stmt.push_str(l);
            if l.contains(';') {
                statement(
                    f,
                    target,
                    sline,
                    &first,
                    &std::mem::take(&mut stmt),
                    &mut cols,
                    &mut pending,
                    &mut out,
                );
            }
        }
        // a table dropped for a redefinition that never came: a plain drop
        if target {
            for d in pending.values() {
                out.push(format!("{f}:{}: {}", d.line, d.text));
            }
        }
    }
    Report {
        findings: out.into_iter().map(|l| run.finding(l)).collect(),
        notes: vec![],
    }
}

#[allow(clippy::too_many_arguments)]
fn statement(
    f: &str,
    target: bool,
    line: usize,
    text: &str,
    stmt: &str,
    cols: &mut HashMap<String, Cols>,
    pending: &mut BTreeMap<String, Dropped>,
    out: &mut Vec<String>,
) {
    let u = stmt.to_uppercase();
    if re(r"^[ \t]*CREATE[ \t]+TABLE").is_match(&u) {
        let t = name_after(
            &u,
            r"^[ \t]*CREATE[ \t]+TABLE[ \t]+(?:IF[ \t]+NOT[ \t]+EXISTS[ \t]+)?",
        );
        cols.insert(t, columns(stmt));
        return;
    }
    if re(r"^[ \t]*ALTER[ \t]+TABLE").is_match(&u) {
        let t = name_after(
            &u,
            r"^[ \t]*ALTER[ \t]+TABLE[ \t]+(?:ONLY[ \t]+)?(?:IF[ \t]+EXISTS[ \t]+)?",
        );
        if re(r"RENAME[ \t]+TO[ \t]").is_match(&u) {
            let n = name_after(&u, r".*RENAME[ \t]+TO[ \t]+");
            if let Some(d) = pending.remove(&n) {
                let now = cols.get(&t).cloned().unwrap_or_default();
                let gone: Vec<String> = d
                    .cols
                    .iter()
                    .filter(|(k, _)| !now.iter().any(|(c, _)| c == k))
                    .map(|(_, shown)| format!("\"{shown}\""))
                    .collect();
                if target && !gone.is_empty() {
                    out.push(format!(
                        "{f}:{}: {} (redefinition drops column {})",
                        d.line,
                        d.text,
                        gone.join(", ")
                    ));
                }
            }
            let c = cols.get(&t).cloned().unwrap_or_default();
            cols.insert(n, c);
            return;
        }
        let entry = cols.entry(t).or_default();
        if re(r"RENAME[ \t]+COLUMN").is_match(&u) {
            let a = name_after(&u, r".*RENAME[ \t]+COLUMN[ \t]+");
            let b = name_after(&u, r".*[ \t]TO[ \t]+");
            entry.retain(|(k, _)| *k != a);
            entry.push((b.clone(), b));
            return;
        }
        let add = re(r#"ADD[ \t]+(?:COLUMN[ \t]+)?("[^"]+"|[A-Z_][A-Z0-9_]*)"#);
        for c in add.captures_iter(&u) {
            let start = c.get(1).map_or(0, |m| m.start());
            let k = unq(&c[1]);
            if matches!(
                k.as_str(),
                "CONSTRAINT" | "PRIMARY" | "FOREIGN" | "UNIQUE" | "CHECK"
            ) {
                continue;
            }
            let shown = unq(stmt.get(start..start + c[1].len()).unwrap_or(&c[1]));
            entry.push((k, shown));
        }
        let drop =
            re(r#"DROP[ \t]+COLUMN[ \t]+(?:IF[ \t]+EXISTS[ \t]+)?("[^"]+"|[A-Z_][A-Z0-9_]*)"#);
        for c in drop.captures_iter(&u) {
            let k = unq(&c[1]);
            entry.retain(|(x, _)| *x != k);
        }
        if target && re(r"DROP[ \t]+COLUMN").is_match(&u) {
            out.push(format!("{f}:{line}: {text}"));
        }
        return;
    }
    if re(r"^[ \t]*DROP[ \t]+TABLE").is_match(&u) {
        let t = name_after(&u, r"^[ \t]*DROP[ \t]+TABLE[ \t]+(?:IF[ \t]+EXISTS[ \t]+)?");
        // a redefinition renames "new_<t>" to <t> later in the same file (its old columns
        // unknown without the earlier migrations: not reported)
        if cols.contains_key(&format!("NEW_{t}")) {
            if let Some(c) = cols.get(&t) {
                pending.insert(
                    t.clone(),
                    Dropped {
                        cols: c.clone(),
                        line,
                        text: text.to_owned(),
                    },
                );
            }
        } else if target {
            out.push(format!("{f}:{line}: {text}"));
        }
        cols.remove(&t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_table_columns() {
        let c = columns(
            "CREATE TABLE \"User\" (\"id\" INTEGER NOT NULL, \"legacyId\" TEXT, CONSTRAINT \"pk\" PRIMARY KEY (\"id\"));",
        );
        assert_eq!(
            c,
            vec![
                ("ID".to_owned(), "id".to_owned()),
                ("LEGACYID".to_owned(), "legacyId".to_owned())
            ]
        );
    }
}

//! Databases and migrations (`sql.sh`): Squawk on the SQL Alembic renders, Alembic's foreign key
//! indexes, Prisma's dropped columns, mapped models a migration would miss.

use std::collections::{BTreeMap, HashSet};

use forge_core::{NoteKind, Report};

use crate::support::data::Run;
use crate::support::util::{basename, dirname, join, last_line, re};
use forge_check::builtins::ToolRun;
use forge_check::readers::Call;

// ---- Squawk

/// The pinned Squawk on `call` through its adapter's reader (`forge_do squawk lint`, §16.5).
fn squawk(run: &Run<'_>, call: &Call) -> forge_check::readers::Read {
    crate::support::read_op(run.opts, run.ctx, run.check, "squawk", "lint", call)
}

// ---- Alembic

fn revision_of(text: &str) -> Option<String> {
    let r = re(r#"^revision[^=]*=[ \t]*['"]([^'"]*)['"]"#);
    text.lines()
        .find_map(|l| r.captures(l).map(|c| c[1].to_owned()))
}

/// `forge_squawk_alembic <revision files>`: lints the SQL each revision's upgrade emits
/// (`alembic upgrade <down_revision>:<revision> --sql`, offline). Merge revisions are left out.
pub fn squawk_alembic(run: &Run<'_>, args: &[String]) -> Report {
    let mut r = Report::default();
    for f in args.iter().filter(|f| !f.is_empty()) {
        let Some(text) = run.read(f) else { continue };
        let Some(rev) = revision_of(&text) else {
            continue;
        };
        let down_re = re(r"^down_revision[^=]*=[ \t]*(.*)$");
        let down = text
            .lines()
            .find_map(|l| down_re.captures(l).map(|c| c[1].to_owned()))
            .unwrap_or_default();
        if down.starts_with('(') || down.starts_with('[') {
            continue;
        }
        let range = if down.is_empty() || down.starts_with("None") {
            rev.clone()
        } else {
            let d = re(r#"^['"]([^'"]*)['"].*$"#)
                .replace(&down, "$1")
                .into_owned();
            format!("{d}:{rev}")
        };
        let out = match run.opts.tools.run(
            run.root(),
            run.root(),
            "alembic",
            "upgrade-sql",
            std::slice::from_ref(&range),
        ) {
            ToolRun::Ran(o) => o,
            ToolRun::Missing(_) => {
                r.notes.push(run.note(
                    NoteKind::MissingTool,
                    "alembic is not installed, so the revisions' SQL is not linted",
                ));
                return r;
            }
            ToolRun::Unsupported(why) => {
                r.notes.push(run.note(NoteKind::NotEnforced, why));
                return r;
            }
        };
        if out.status != 0 {
            r.notes.push(run.note(
                NoteKind::Environment,
                format!(
                    "{f} is not linted: alembic upgrade {range} --sql failed ({})",
                    last_line(&out.stderr)
                ),
            ));
            continue;
        }
        let read = squawk(
            run,
            &Call {
                texts: vec![(f.clone(), out.stdout.clone())],
                ..Call::default()
            },
        );
        if !read.notes.is_empty() {
            r.notes.extend(read.notes);
            return r;
        }
        let hits = read.hits;
        if hits.is_empty() {
            continue;
        }
        let mut msg = format!(
            "the SQL that alembic upgrade {range} --sql renders breaks the running app during a deploy (line numbers are in that SQL):"
        );
        for h in hits {
            let field = |k: &str| h.fields.get(k).cloned().unwrap_or_default();
            msg.push_str(&format!(
                "\n  line {}: {}: {}",
                field("line"),
                field("code"),
                field("message")
            ));
        }
        r.findings.push(run.at(f, None, msg));
    }
    r
}

/// The quoted ids of a line's value (`["a", "b"]`, `"a"`).
fn quoted_ids(s: &str) -> Vec<String> {
    re(r#"["']([^"']+)["']"#)
        .captures_iter(s)
        .map(|c| c[1].to_owned())
        .collect()
}

/// `forge_alembic_targets`: the revision files to examine: the in-scope changed ones, else
/// (`--all`) the head revisions' (no file names them as a down_revision), so revisions written
/// before a rule was adopted do not fail CI.
fn alembic_targets(run: &Run<'_>) -> Vec<String> {
    if !run.files().is_empty() {
        return run
            .files()
            .iter()
            .filter(|f| f.ends_with(".py") && run.role("@alembic-migrations", f))
            .cloned()
            .collect();
    }
    let mut revs: Vec<String> = run
        .role_files("@alembic-migrations")
        .into_iter()
        .filter(|f| f.ends_with(".py"))
        .collect();
    revs.sort();
    let mut rev: BTreeMap<String, String> = BTreeMap::new();
    let mut down: HashSet<String> = HashSet::new();
    for f in &revs {
        let Some(t) = run.read(f) else { continue };
        for l in t.lines() {
            if let Some(v) = re(r"^revision[^=]*=(.*)$").captures(l) {
                if let Some(id) = quoted_ids(&v[1]).into_iter().next() {
                    rev.insert(f.clone(), id);
                }
            } else if let Some(v) = re(r"^down_revision[^=]*=(.*)$").captures(l) {
                down.extend(quoted_ids(&v[1]));
            }
        }
    }
    rev.into_iter()
        .filter(|(_, id)| !down.contains(id))
        .map(|(f, _)| f)
        .collect()
}

/// The position of the bracket closing the one at `p` (strings skipped); the end otherwise.
fn close_of(s: &[u8], p: usize) -> usize {
    let mut d = 0i32;
    let mut q: Option<u8> = None;
    let mut i = p;
    while i < s.len() {
        let c = s[i];
        if let Some(qc) = q {
            if c == b'\\' {
                i += 1;
            } else if c == qc {
                q = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => q = Some(c),
            b'(' | b'[' => d += 1,
            b')' | b']' => {
                d -= 1;
                if d == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    s.len().saturating_sub(1)
}

/// The quoted strings of `t` (the first only unless `all`).
fn strings(t: &str, all: bool) -> Vec<String> {
    let mut v: Vec<String> = re(r#"["']([^"']*)["']"#)
        .captures_iter(t)
        .map(|c| c[1].to_owned())
        .collect();
    if !all {
        v.truncate(1);
    }
    v
}

/// The first `[...]` of `t`.
fn first_list(t: &str) -> &str {
    let Some(p) = t.find('[') else { return "" };
    let rest = &t[p..];
    let end = close_of(rest.as_bytes(), 0);
    &rest[..=end.min(rest.len() - 1)]
}

/// The body of `def <name>(...)` at the top level: its lines (comment lines blanked) and the
/// line number of the first.
fn function_body(text: &str, name: &str) -> Option<(Vec<String>, usize)> {
    let head = re(&format!(r"^def[ \t]+{name}[ \t]*\("));
    let mut lines = text.lines().enumerate();
    let first = lines.find(|(_, l)| head.is_match(l))?.0 + 2;
    let mut body = vec![];
    for (_, raw) in lines {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if re(r"^[^ \t#]").is_match(line) {
            break;
        }
        body.push(if re(r"^[ \t]*#").is_match(line) {
            String::new()
        } else {
            line.to_owned()
        });
    }
    Some((body, first))
}

/// `forge_alembic_fk_index`: in each revision's upgrade(), a column that gets a foreign key
/// also leads an index (the rule's `when.facts` leaves MySQL out, which indexes them).
pub fn alembic_fk_index(run: &Run<'_>, _args: &[String]) -> Report {
    let mut r = Report::default();
    for f in alembic_targets(run) {
        let Some(text) = run.read(&f) else { continue };
        let Some((body, first)) = function_body(&text, "upgrade") else {
            continue;
        };
        let mut s = String::new();
        let mut starts = vec![];
        for l in &body {
            starts.push(s.len());
            s.push_str(l);
            s.push('\n');
        }
        let line_of = |p: usize| -> u32 {
            let k = starts.iter().rposition(|&st| st <= p).unwrap_or(0);
            (first + k) as u32
        };
        let bytes = s.as_bytes();
        let mut fk: Vec<(String, u32)> = vec![];
        let mut cov: HashSet<String> = HashSet::new();
        let call = re(
            r"(?:^|[^A-Za-z0-9_])(Column|ForeignKeyConstraint|create_foreign_key|create_index|PrimaryKeyConstraint|UniqueConstraint|Index)\(",
        );
        let mut off = 0;
        while let Some(c) = call.captures(&s[off..]) {
            let name = c[1].to_owned();
            let po = off + c.get(0).map_or(0, |m| m.end()) - 1;
            let pc = close_of(bytes, po);
            let args = &s[po + 1..pc.max(po + 1)];
            let add_fk = |fk: &mut Vec<(String, u32)>, col: String| {
                if !col.is_empty() && !fk.iter().any(|(c, _)| *c == col) {
                    fk.push((col, line_of(po)));
                }
            };
            match name.as_str() {
                "Column" => {
                    if re(r#"^[ \t\n]*["']"#).is_match(args) {
                        let col = strings(args, false)
                            .pop()
                            .unwrap_or_default()
                            .to_lowercase();
                        if re(r"(?:^|[^A-Za-z0-9_])ForeignKey\(").is_match(args) {
                            add_fk(&mut fk, col.clone());
                        }
                        if re(r"(index|primary_key|unique)[ \t]*=[ \t]*True").is_match(args) {
                            cov.insert(col);
                        }
                    }
                }
                "ForeignKeyConstraint" | "create_foreign_key" => {
                    let col = strings(first_list(args), false)
                        .pop()
                        .unwrap_or_default()
                        .to_lowercase();
                    add_fk(&mut fk, col);
                }
                "create_index" => cov.extend(
                    strings(first_list(args), false)
                        .into_iter()
                        .map(|c| c.to_lowercase()),
                ),
                "Index" => cov.extend(strings(args, true).get(1).map(|c| c.to_lowercase())),
                _ => cov.extend(strings(args, false).into_iter().map(|c| c.to_lowercase())),
            }
            off = po + 1;
        }
        let u = s.to_uppercase();
        let ci = re(r"CREATE[ \t\n]+(?:UNIQUE[ \t\n]+)?INDEX[^(]*\([ \t\n]*");
        for m in ci.find_iter(&u) {
            let t: String = u[m.end()..]
                .chars()
                .take_while(|c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_' || *c == '"'
                })
                .filter(|c| *c != '"')
                .collect();
            cov.insert(t.to_lowercase());
        }
        for (col, line) in fk {
            if cov.contains(&col) {
                continue;
            }
            r.findings.push(run.at(
                &f,
                Some(line),
                format!(
                    "foreign key column \"{col}\" gets no index that leads with it in this revision; PostgreSQL and SQLite do not index referencing columns, so joins on it and deletes of the referenced rows scan the table. If it is queried or the parent rows are deleted, add op.create_index(..., [\"{col}\"]) (index=True on the model mapped_column, then autogenerate); otherwise say why not."
                ),
            ));
        }
    }
    r
}

/// `forge_mentions <text> <name>`: the name appears as a word outside comment lines.
fn mentions(text: &str, name: &str) -> bool {
    let w = re(&format!(
        r"(?:^|[^A-Za-z0-9_]){}(?:[^A-Za-z0-9_]|$)",
        regex::escape(name)
    ));
    text.lines()
        .filter(|l| !re(r"^[ \t]*#").is_match(l))
        .any(|l| w.is_match(l))
}

/// The modules an `__init__.py` imports (their last name component).
fn imported_modules(init: &str) -> Vec<String> {
    let mut out = vec![];
    for l in init.lines() {
        if re(r"^[ \t]*from[ \t]+\.[ \t]+import[ \t]").is_match(l) {
            let s = re(r"^.*import[ \t]+")
                .replace(l, "")
                .replace(['(', ')', ','], " ");
            out.extend(
                s.split_whitespace()
                    .filter(|w| *w != "as")
                    .map(str::to_owned),
            );
        } else if let Some(c) = re(r"^[ \t]*from[ \t]+([A-Za-z0-9_.]+)[ \t]+import").captures(l) {
            out.push(c[1].rsplit('.').next().unwrap_or("").to_owned());
        } else if let Some(c) = re(r"^[ \t]*import[ \t]+([A-Za-z0-9_.]+)").captures(l) {
            out.push(c[1].rsplit('.').next().unwrap_or("").to_owned());
        }
    }
    out
}

/// `forge_models_registered`: a module of a models package that maps a table is imported by
/// the package's `__init__.py` when that file is the registry (it imports other modules of the
/// package that map tables), or by alembic/env.py.
pub fn models_registered(run: &Run<'_>, _args: &[String]) -> Report {
    let files: Vec<String> = if !run.files().is_empty() {
        run.files().to_vec()
    } else {
        run.ls_files(&[
            "-co",
            "--exclude-standard",
            "--",
            "models/*.py",
            "*/models/*.py",
        ])
    };
    let mut r = Report::default();
    for f in files {
        let b = basename(&f);
        if b == "__init__.py" || b == "conftest.py" || b.starts_with("test_") || !b.ends_with(".py")
        {
            continue;
        }
        let Some(text) = run.read(&f) else { continue };
        let d = dirname(&f);
        let m = b.trim_end_matches(".py");
        let Some(init) = run.read(&join(&d, "__init__.py")) else {
            continue;
        };
        let mut classes = vec![];
        let mut cur: Option<(usize, String)> = None;
        for (i, l) in text.lines().enumerate() {
            if let Some(c) = re(r"^class[ \t]+([A-Za-z_][A-Za-z0-9_]*)").captures(l) {
                cur = Some((i + 1, c[1].to_owned()));
                continue;
            }
            if re(r"^[^ \t#\r]").is_match(l) {
                cur = None;
            }
            if cur.is_some() && re(r"^[ \t]+__tablename__[ \t]*[:=]").is_match(l) {
                classes.extend(cur.take());
            }
        }
        if classes.is_empty() || mentions(&init, m) {
            continue;
        }
        if run.read("alembic/env.py").is_some_and(|t| mentions(&t, m)) {
            continue;
        }
        let registry = imported_modules(&init).iter().any(|x| {
            x != m
                && run
                    .read(&join(&d, &format!("{x}.py")))
                    .is_some_and(|t| t.contains("__tablename__"))
        });
        if !registry {
            continue;
        }
        for (line, class) in classes {
            r.findings.push(run.at(
                &f,
                Some(line as u32),
                format!(
                    "model {class} is not imported by {}, which imports the other models: Base.metadata will not have its table, so autogenerate writes no migration for it and alembic check passes. Import it there.",
                    join(&d, "__init__.py")
                ),
            ));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_list_of_a_call() {
        assert_eq!(
            first_list("None, \"u\", [\"team_id\"], [\"id\"]"),
            "[\"team_id\"]"
        );
    }
}

//! Table-expanded grep (§6.2): a grep target's `patterns`, rendered from the rows of a
//! tab-separated table of the pack when the rule loads. The engine knows cells, row tests and
//! placeholders; which table, which rows, the patterns and the findings are the rule's.

use std::sync::LazyLock;

use regex::Regex;

use crate::model::{CellTest, GrepTarget, RenderedPattern};

/// A table: its columns (the header) and rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

static PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([a-z][a-z0-9_-]*)\}").expect("regex"));

impl Table {
    /// The header is the comment line holding a tab (`#id<TAB>provider…`); the rows, the lines
    /// that are not empty or comments, each with as many cells as the header has columns.
    pub fn parse(text: &str) -> Result<Table, String> {
        let mut t = Table::default();
        for (i, l) in text.lines().enumerate() {
            if l.trim().is_empty() {
                continue;
            }
            if let Some(c) = l.strip_prefix('#') {
                if t.columns.is_empty() && c.contains('\t') {
                    t.columns = c.split('\t').map(|x| x.trim().to_string()).collect();
                }
                continue;
            }
            if t.columns.is_empty() {
                return Err(format!(
                    "line {}: a row before the header (a comment line holding a tab: #<column><TAB><column>…)",
                    i + 1
                ));
            }
            let cells: Vec<String> = l.split('\t').map(str::to_string).collect();
            if cells.len() != t.columns.len() {
                return Err(format!(
                    "line {}: {} cells, the header has {} columns",
                    i + 1,
                    cells.len(),
                    t.columns.len()
                ));
            }
            t.rows.push(cells);
        }
        if t.columns.is_empty() {
            return Err("no header (a comment line holding a tab: #<column><TAB><column>…)".into());
        }
        Ok(t)
    }

    fn column(&self, name: &str) -> Result<usize, String> {
        self.columns
            .iter()
            .position(|c| c == name)
            .ok_or_else(|| format!("the table has no column {name:?}"))
    }

    /// The rows every test holds for.
    fn select(
        &self,
        tests: Option<&indexmap::IndexMap<String, CellTest>>,
    ) -> Result<Vec<&Vec<String>>, String> {
        let tests: Vec<(usize, &CellTest)> = tests
            .into_iter()
            .flatten()
            .map(|(c, t)| Ok((self.column(c)?, t)))
            .collect::<Result<_, String>>()?;
        Ok(self
            .rows
            .iter()
            .filter(|r| tests.iter().all(|(i, t)| t.holds(&r[*i])))
            .collect())
    }
}

/// A cell as a literal in a POSIX ERE.
pub fn ere_literal(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    for ch in cell.chars() {
        if "\\.[]()*+?{}|^$".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// `text` with each `{<column>}` replaced by the row's cell (through `cell`); a name that is
/// not a column is an error.
fn fill(
    text: &str,
    table: Option<&Table>,
    row: Option<&Vec<String>>,
    cell: &dyn Fn(&str) -> String,
    kept: &[&str],
) -> Result<String, String> {
    let mut err = None;
    let out = PLACEHOLDER.replace_all(text, |c: &regex::Captures| {
        let name = &c[1];
        if kept.contains(&name) {
            return c[0].to_string();
        }
        match (table, row) {
            (Some(t), Some(r)) => match t.column(name) {
                Ok(i) => cell(&r[i]),
                Err(e) => {
                    err.get_or_insert(e);
                    String::new()
                }
            },
            _ => {
                err.get_or_insert(format!(
                    "{{{name}}} names a column, and the pattern is rendered for no row (`rows` and `table`)"
                ));
                String::new()
            }
        }
    });
    match err {
        Some(e) => Err(e),
        None => Ok(out.into_owned()),
    }
}

/// The target's patterns rendered from `table` (`None`: the target names none).
pub fn render(t: &GrepTarget, table: Option<&Table>) -> Result<Vec<RenderedPattern>, String> {
    let Some(patterns) = &t.patterns else {
        return Ok(Vec::new());
    };
    // a record's key is the finding's own (§6.2 records)
    let kept: &[&str] = if t.records.is_some() { &["key"] } else { &[] };
    let mut out = Vec::new();
    for p in patterns {
        let unless = match &p.unless {
            None => None,
            Some(u) if u.matches.is_some() => {
                if u.column.is_some() || u.rows.is_some() {
                    return Err("unless: a column (with rows) or matches, not both".into());
                }
                None
            }
            Some(u) => {
                let tab = table.ok_or("unless reads the table: the target names none")?;
                let column = u.column.as_deref().ok_or("unless: a column, or matches")?;
                let i = tab.column(column)?;
                let cells = tab
                    .select(u.rows.as_ref())?
                    .into_iter()
                    .map(|r| r[i].clone())
                    .collect();
                Some((u.group, cells))
            }
        };
        let rows: Vec<Option<&Vec<String>>> = match &p.rows {
            None => vec![None],
            Some(tests) => {
                let tab = table.ok_or("rows are a table's: the target names none")?;
                tab.select(Some(tests))?.into_iter().map(Some).collect()
            }
        };
        for row in rows {
            out.push(RenderedPattern {
                pattern: fill(&p.pattern, table, row, &|c| ere_literal(c), &[])?,
                says: p
                    .says
                    .as_deref()
                    .map(|s| fill(s, table, row, &str::to_string, kept))
                    .transpose()?,
                unless: unless.clone(),
                unless_matches: p
                    .unless
                    .as_ref()
                    .and_then(|u| u.matches.clone().map(|m| (u.group, m))),
                at: p.at,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, TablePattern, TableUnless};

    const TSV: &str = "# models\n#id\tstatus\tuse\nold-1\tretired\tnew-1\nold.2\tdeprecated\t-\nnew-1\tactive\t-\n";

    fn target(patterns: Vec<TablePattern>) -> GrepTarget {
        GrepTarget {
            mode: Mode::Advise,
            pattern: String::new(),
            ignore_case: None,
            prose: false,
            table: Some("t.tsv".into()),
            patterns: Some(patterns),
            rendered: Vec::new(),
            records: None,
            key: Vec::new(),
            after: None,
            installs: None,
        }
    }

    fn pat(pattern: &str, rows: Option<&[(&str, CellTest)]>, says: Option<&str>) -> TablePattern {
        TablePattern {
            pattern: pattern.into(),
            rows: rows.map(|r| r.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()),
            unless: None,
            says: says.map(str::to_string),
            at: None,
        }
    }

    #[test]
    fn rows_render_patterns_and_findings() {
        let t = Table::parse(TSV).unwrap();
        assert_eq!(t.columns, ["id", "status", "use"]);
        let r = render(
            &target(vec![
                pat(
                    "\"({id})\"",
                    Some(&[("status", CellTest::One("!active".into()))]),
                    Some("{id} is {status}; use {use}, not {1}"),
                ),
                pat(
                    "x{2}",
                    Some(&[("id", CellTest::Any(vec!["new-1".into(), "none".into()]))]),
                    None,
                ),
            ]),
            Some(&t),
        )
        .unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].pattern, "\"(old-1)\"");
        assert_eq!(
            r[0].says.as_deref(),
            Some("old-1 is retired; use new-1, not {1}")
        );
        assert_eq!(r[1].pattern, "\"(old\\.2)\"");
        // an interval is not a column
        assert_eq!(r[2].pattern, "x{2}");
        assert_eq!(r[2].says, None);
    }

    #[test]
    fn unless_is_an_allowlist_of_cells() {
        let t = Table::parse(TSV).unwrap();
        let mut p = pat("\"(new-[0-9])\"", None, Some("{1} is unknown"));
        p.unless = Some(TableUnless {
            group: 1,
            column: Some("id".into()),
            rows: Some([("status".to_string(), CellTest::One("active".into()))].into()),
            matches: None,
        });
        let r = render(&target(vec![p]), Some(&t)).unwrap();
        assert_eq!(r[0].unless, Some((1, vec!["new-1".to_string()])));
    }

    #[test]
    fn errors_name_the_column_or_line() {
        let t = Table::parse(TSV).unwrap();
        let e = render(
            &target(vec![pat(
                "{nope}",
                Some(&[("status", CellTest::One("retired".into()))]),
                None,
            )]),
            Some(&t),
        )
        .unwrap_err();
        assert!(e.contains("no column \"nope\""), "{e}");
        let e = render(&target(vec![pat("{id}", None, None)]), Some(&t)).unwrap_err();
        assert!(e.contains("rendered for no row"), "{e}");
        assert!(
            Table::parse("#a\tb\nx\n")
                .unwrap_err()
                .contains("1 cells, the header has 2")
        );
        assert!(
            Table::parse("x\ty\n")
                .unwrap_err()
                .contains("before the header")
        );
    }
}

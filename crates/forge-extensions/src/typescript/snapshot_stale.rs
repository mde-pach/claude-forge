//! `snapshot-stale`: at the turn's end only. A changed source file whose added lines hold a string literal in an
//! expression or an object literal key, imported directly (a relative import) by a test that compares output with
//! snapshots or golden files, while no snapshot or golden file changed in the turn. A test that uses only inline
//! snapshots counts as updated when it changed.

use std::collections::{BTreeMap, BTreeSet};

use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::Tsx;
use forge_sdk::action::{ActionResponse, Attribution, Change, LineRange, Location, Nowhere, Trigger};
use forge_sdk::files::FileView;
use forge_sdk::{Registry, kind};

use crate::support::text::{dir_of, join};
use crate::support::walk::walk;
use crate::support::{Answer, Call, ExtError, candidate, regex, respond};

/// What the agent reads after the files whose snapshots are stale.
const HINT: &str = "Output-producing code changed but its snapshots did not: run the snapshot tests with inputs that exercise the new output and update them.";

/// At most this many stale files are shown.
const MAX_SHOWN: usize = 10;

/// The syntax a string literal in it is no output value of.
const TYPE_CONTEXT: &[&str] = &[
    "import_statement",
    "type_annotation",
    "literal_type",
    "interface_declaration",
    "type_alias_declaration",
    "type_arguments",
];

/// Registers `snapshot-stale`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("snapshot-stale", |req, ports| respond(req, ports, check));
}

fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    let snapshot_file = regex!(r"\.snap$|(^|/)(__snapshots__|testdata|golden|__golden__)/|\.golden(\.|$)");
    let Some(change) = call.change() else {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    };
    if call.req.trigger != Trigger::TurnEnd || change.changed.iter().any(|f| snapshot_file.is_match(f)) {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let mut sources = BTreeSet::new();
    for f in call.files() {
        let Some(ranges) = change.added.get(f).filter(|r| !r.is_empty()) else {
            continue;
        };
        if call.read(f)?.is_some_and(|t| output_values_added(&t, ranges)) {
            sources.insert(f.clone());
        }
    }
    if sources.is_empty() {
        return Ok(ActionResponse::ran(found, Attribution::ByFile));
    }
    let by_stem: BTreeMap<String, &String> = sources.iter().map(|s| (stem(s), s)).collect();
    let mut stale: BTreeSet<(&String, String)> = BTreeSet::new();
    for t in test_files(call.unit())? {
        for f in importers(call, change, &t, &by_stem)? {
            stale.insert((f, t.clone()));
        }
    }
    for (f, t) in stale.into_iter().take(MAX_SHOWN) {
        found.push(call.at_file(f, format!("imported by {t}, which compares output with snapshots or golden files")));
    }
    if !found.is_empty() {
        found.push(candidate(Location::Nowhere(Nowhere::Nowhere), HINT, call.severity()));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The sources (of `by_stem`) the test `t` imports, when it compares output with snapshots or golden files and was
/// not itself updated.
fn importers<'s>(
    call: &Call<'_>,
    change: &Change,
    t: &str,
    by_stem: &BTreeMap<String, &'s String>,
) -> Result<Vec<&'s String>, ExtError> {
    // a snapshot matcher, a string naming a path under testdata/ or golden/, or a .golden file (never the word
    // "golden" in prose)
    let uses = regex!(
        r#"toMatch(File|Inline)?Snapshot\(|["'`](?:[^"'`\n]*/)?(?:testdata|golden|__golden__)/|["'`][^"'`\n]*\.golden(?:[."'`])"#
    );
    let uses_files = regex!(
        r#"toMatch(File)?Snapshot\(|["'`](?:[^"'`\n]*/)?(?:testdata|golden|__golden__)/|["'`][^"'`\n]*\.golden(?:[."'`])"#
    );
    let Some(text) = call.read(t)? else {
        return Ok(Vec::new());
    };
    if !uses.is_match(&text) || (change.changed.iter().any(|c| c == t) && !uses_files.is_match(&text)) {
        return Ok(Vec::new());
    }
    let dir = dir_of(t);
    Ok(regex!(r#"(?:from|require\(|import\()\s*["'](\.[^"']*)["']"#)
        .captures_iter(&text)
        .filter_map(|c| {
            let s = stem(&normalize(&join(dir, &c[1])));
            by_stem.get(&s).or_else(|| by_stem.get(&format!("{s}/index"))).copied()
        })
        .collect())
}

/// The unit's test files (`.test.`, `.spec.`, `__tests__/`), by path.
fn test_files(unit: &FileView) -> Result<Vec<String>, ExtError> {
    walk(unit, &[], |p| p.contains(".test.") || p.contains(".spec.") || p.contains("__tests__/"))
}

/// A module path without its extension.
fn stem(p: &str) -> String {
    regex!(r"\.(d\.)?[cm]?[jt]sx?$").replace(p, "").into_owned()
}

/// `a/./b/../c` → `a/c`.
fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." if !out.is_empty() => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

/// Whether an added line holds an output value: a string literal in an expression (not in an import, a re-export, a
/// type annotation, a literal type, an interface, a type alias or type arguments), or an object literal key.
fn output_values_added(text: &str, added: &[LineRange]) -> bool {
    let on_added = |line: usize| {
        let l = u32::try_from(line + 1).unwrap_or(u32::MAX);
        added.iter().any(|r| r.0 <= l && l <= r.1)
    };
    let root = Tsx.ast_grep(text);
    root.root().dfs().any(|n| {
        let kind = n.kind();
        let (a, b) = match kind.as_ref() {
            "string" | "template_string" => {
                let in_type = n.ancestors().any(|p| {
                    let k = p.kind();
                    TYPE_CONTEXT.contains(&k.as_ref())
                        || (k == "export_statement" && p.field("source").is_some_and(|s| s.kind() == "string"))
                });
                if in_type {
                    return false;
                }
                (n.start_pos().line(), n.end_pos().line())
            }
            "pair" | "shorthand_property_identifier" if n.parent().is_some_and(|p| p.kind() == "object") => {
                (n.start_pos().line(), n.start_pos().line())
            }
            _ => return false,
        };
        (a..=b).any(on_added)
    })
}

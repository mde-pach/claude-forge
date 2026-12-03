//! The ai-models data file (packs/ai-models/models.tsv) rendered into the ast-grep rules that
//! need it (the grep rules render it themselves when they load: `table: models.tsv`, §6.2).
//! A rule line that follows a `# models.tsv: <kind>` comment holds the rendered value; this test
//! fails while a rule differs from the data file, and rewrites the rules after an edit of the
//! data file with `FORGE_BLESS=1 cargo test -p forge-packs --test models_tsv`.
//!
//! Kinds:
//! - `rejects <feature>`: ast-grep regex, a string literal naming a model that rejects <feature>.

use std::path::{Path, PathBuf};

struct Row {
    id: String,
    rejects: Vec<String>,
    suffixed: bool,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
}

fn load(text: &str) -> Vec<Row> {
    let mut out = vec![];
    for (i, l) in text.lines().enumerate() {
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        assert!(
            f.len() == 7
                && ["active", "deprecated", "retired", "retired-ambiguous"].contains(&f[2])
                && ["-", "suffixed"].contains(&f[6]),
            "models.tsv: line {}: id<TAB>provider<TAB>active|deprecated|retired|retired-ambiguous<TAB>retires<TAB>replacement<TAB>rejects<TAB>suffixed|-",
            i + 1
        );
        assert!(
            !(f[2] == "deprecated" && f[4] == "-"),
            "models.tsv: deprecated {} names no replacement",
            f[0]
        );
        out.push(Row {
            id: f[0].into(),
            rejects: if f[5] == "-" {
                vec![]
            } else {
                f[5].split(',').map(str::to_owned).collect()
            },
            suffixed: f[6] == "suffixed",
        });
    }
    out
}

/// A row's id as a regex alternative, with its suffixed variants.
fn alternative(r: &Row) -> String {
    let id = r.id.replace('.', "\\.");
    if r.suffixed {
        format!("{id}(-[a-z0-9-]+)?")
    } else {
        id
    }
}

fn render(kind: &str, rows: &[Row]) -> String {
    let mut parts = kind.split_whitespace();
    let name = parts.next().unwrap_or_default();
    let arg = parts.next().unwrap_or_default();
    let alts = |keep: &dyn Fn(&Row) -> bool| {
        rows.iter()
            .filter(|r| keep(r))
            .map(alternative)
            .collect::<Vec<_>>()
            .join("|")
    };
    match name {
        "rejects" => {
            let ids = alts(&|r| r.rejects.iter().any(|x| x == arg));
            assert!(!ids.is_empty(), "models.tsv: no model rejects {arg:?}");
            format!("^[\"'](anthropic\\.)?({ids})[\"']$")
        }
        _ => panic!("unknown models.tsv kind {kind:?}"),
    }
}

/// The rule file with every marked line rendered from the data file.
fn render_file(text: &str, rows: &[Row]) -> String {
    let key = regex::Regex::new(r"^(\s*(?:- )?[A-Za-z_]+: )").unwrap();
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for i in 0..lines.len() {
        let Some(kind) = lines[i].trim().strip_prefix("# models.tsv: ") else {
            continue;
        };
        let kind = kind.trim().to_owned();
        let next = lines.get(i + 1).cloned().unwrap_or_default();
        let lead = key
            .captures(&next)
            .unwrap_or_else(|| panic!("\"# models.tsv: {kind}\" must precede a key: value line"))
            [1]
        .to_owned();
        lines[i + 1] = format!("{lead}'{}'", render(&kind, rows).replace('\'', "''"));
    }
    lines.join("\n")
}

fn rule_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            rule_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "yaml")
            && std::fs::read_to_string(&p)
                .unwrap()
                .contains("# models.tsv: ")
        {
            out.push(p);
        }
    }
}

#[test]
fn rules_are_rendered_from_models_tsv() {
    let rows = load(&std::fs::read_to_string(root().join("ai-models/models.tsv")).unwrap());
    let mut files = vec![];
    rule_files(&root(), &mut files);
    assert!(files.len() >= 3, "marked rule files: {files:?}");
    let bless = std::env::var_os("FORGE_BLESS").is_some();
    let mut stale = vec![];
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let next = render_file(&text, &rows);
        if next != text {
            if bless {
                std::fs::write(&f, next).unwrap();
            } else {
                stale.push(f.display().to_string());
            }
        }
    }
    assert!(
        stale.is_empty(),
        "rules differ from models.tsv (FORGE_BLESS=1 rewrites them): {stale:?}"
    );
}

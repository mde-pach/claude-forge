//! `$OUT_DIR/tables.rs`: `TABLE_FILES`, the file names of the packs' grep tables (a rule's
//! `table: <file>`, §6.2), which are Forge's internals: no agent-facing text names them. Read
//! from the rule files' lines (`table: models.tsv`) so this crate depends on no pack loader.

use std::fs;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let packs = manifest.join("../../packs");
    println!("cargo::rerun-if-changed={}", packs.display());
    let mut all = Vec::new();
    files(&packs, &mut all);
    let mut names: Vec<String> = all
        .iter()
        .filter(|p| {
            p.extension().is_some_and(|x| x == "yaml")
                && p.parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|n| n == "rules")
        })
        .flat_map(|p| {
            fs::read_to_string(p)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.trim().strip_prefix("table:"))
                .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(
        out.join("tables.rs"),
        format!("const TABLE_FILES: &[&str] = &{names:?};\n"),
    )
    .expect("tables.rs");
}

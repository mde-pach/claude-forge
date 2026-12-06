//! Loads the bundled packs with an inventory that has every grammar and accepts every ast-grep rule, and prints
//! the issues grouped by kind (the spec reference a message ends with, else its first words).
//!
//! `cargo run -p forge-packs --example load_packs [-- --all]`: `--all` prints every issue of every group, else
//! the first five of each.
//!
//! Code entries are not faked: the extension registry does not exist yet, so the 02.40 errors ("this Forge has no
//! … extension") are expected.

use std::collections::BTreeMap;
use std::path::Path;

use forge_packs::ids::DataName;
use forge_packs::{Catalog, CodeKind, Inputs, Inventory, Issue, IssueLevel};
use serde_json::Value;

/// Every grammar the packs name is present; every ast-grep rule compiles.
struct Everything {
    grammars: Vec<String>,
}

impl Inventory for Everything {
    fn code(&self) -> Vec<(CodeKind, String)> {
        Vec::new()
    }

    fn grammars(&self) -> Vec<String> {
        self.grammars.clone()
    }

    fn data_schema(&self, _: &DataName) -> Option<Value> {
        None
    }

    fn check_ast_grep(&self, _: &str, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

/// The values of every `grammar:` line under `packs/`.
fn grammars(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            grammars(&path, out);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                if let Some(rest) = line.trim_start().strip_prefix("grammar:") {
                    let g = rest.trim().trim_matches(['"', '\'']).to_owned();
                    if !g.is_empty() && !out.contains(&g) {
                        out.push(g);
                    }
                }
            }
        }
    }
}

/// The group an issue falls in: the `(NN.M)` its message ends with, else its first four words.
fn kind(issue: &Issue) -> String {
    let m = issue.message.trim_end();
    if m.ends_with(')')
        && let Some(open) = m.rfind('(')
    {
        let r = &m[open + 1..m.len() - 1];
        if r.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return r.to_owned();
        }
    }
    m.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}

fn main() {
    let all = std::env::args().any(|a| a == "--all");
    let mut g = Vec::new();
    grammars(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs"), &mut g);
    let inventory = Everything { grammars: g };
    let issues: Vec<Issue> = match Catalog::load(&Inputs::bundled_only(), &inventory) {
        Ok(catalog) => {
            println!(
                "-- loaded {} packs, {} rules, {} tools",
                catalog.packs().count(),
                catalog.rules().count(),
                catalog.tools().count()
            );
            catalog.warnings().iter().cloned().collect()
        }
        Err(issues) => issues.into_vec(),
    };
    let mut groups: BTreeMap<(&str, String), Vec<&Issue>> = BTreeMap::new();
    for i in &issues {
        groups.entry((i.level.as_str(), kind(i))).or_default().push(i);
    }
    for ((level, k), list) in &groups {
        println!("== {level} [{k}]: {}", list.len());
        for i in list.iter().take(if all { usize::MAX } else { 5 }) {
            println!("   {i}");
        }
    }
    let errors = issues.iter().filter(|i| i.level == IssueLevel::Error).count();
    println!("-- {errors} errors, {} warnings", issues.len() - errors);
}

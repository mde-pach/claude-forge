//! Loads the bundled packs with the pack code registries this workspace builds (forge-ecosystems and
//! forge-extensions) and prints the registry's issues against the Catalog and the loader's 02.40 errors (a code
//! entry this Forge has no function for).
//!
//! `cargo run -p forge-extensions --example load_catalog`. Grammars are not checked here: every grammar the packs
//! name is taken as present and every ast-grep rule as compiling.

use std::path::Path;

use forge_packs::{Catalog, Inputs, Issue, IssueLevel};
use forge_sdk::{Built, Grammars, Registry};
use serde_json::Value;

/// Every grammar the packs name; every ast-grep rule compiles.
struct Everything(Vec<String>);

impl Grammars for Everything {
    fn grammars(&self) -> Vec<String> {
        self.0.clone()
    }

    fn check_ast_grep(&self, _: &str, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

/// The values of every `grammar:` line under `dir`.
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

fn main() {
    let mut registry = Registry::new();
    forge_ecosystems::register(&mut registry);
    forge_extensions::register(&mut registry);
    let mut g = Vec::new();
    grammars(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs"), &mut g);
    let everything = Everything(g);
    let built = Built { registry: &registry, grammars: &everything };
    let issues: Vec<Issue> = match Catalog::load(&Inputs::bundled_only(), &built) {
        Ok(catalog) => {
            for issue in registry.check(&catalog) {
                println!("registry: {issue}");
            }
            catalog.warnings().iter().cloned().collect()
        }
        Err(issues) => issues.into_vec(),
    };
    let errors: Vec<&Issue> = issues.iter().filter(|i| i.level == IssueLevel::Error).collect();
    for i in &errors {
        println!("error: {i}");
    }
    let code = errors.iter().filter(|i| i.message.contains("02.40")).count();
    println!("-- {} errors ({code} of 02.40), {} warnings", errors.len(), issues.len() - errors.len());
}

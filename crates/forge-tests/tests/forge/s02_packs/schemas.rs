//! 02.50: the JSON Schema of every file kind is a file of the repository, `schemas/<kind>.schema.json`, generated
//! from the types the loader reads (R224).

use std::path::Path;
use std::process::Command;

use forge_tests::paths::workspace_root;

/// Every file below `dir`, as (path relative to `dir`, text), sorted.
fn tree(dir: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).expect("below the root").to_string_lossy().replace('\\', "/");
                out.push((rel, std::fs::read_to_string(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn s02_50_the_committed_schemas_are_the_generated_ones() {
    let root = workspace_root();
    let generated = tempfile::tempdir().expect("a temporary directory");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let status = Command::new(cargo)
        .args(["run", "--quiet", "--locked", "-p", "forge-packs", "--example", "schemas", "--"])
        .arg(generated.path())
        .current_dir(&root)
        .status()
        .expect("cargo runs");
    assert!(status.success(), "cargo run -p forge-packs --example schemas failed");

    let committed = tree(&root.join("schemas"));
    let fresh = tree(generated.path());
    let names = |t: &[(String, String)]| t.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(&committed),
        names(&fresh),
        "schemas/ does not hold exactly the generated files: run `cargo run -p forge-packs --example schemas -- schemas`"
    );
    for ((name, old), (_, new)) in committed.iter().zip(&fresh) {
        assert!(
            old == new,
            "schemas/{name} differs from the generated schema: run `cargo run -p forge-packs --example schemas -- schemas`"
        );
    }
}

//! 02.50: the repository's `schemas/` holds exactly the JSON Schema of every file kind and engine data name, as the
//! loader's types generate them. When they differ this test writes the generated ones there and fails: commit them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn committed(dir: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path.strip_prefix(root).expect("below the root").to_string_lossy().replace('\\', "/");
                out.insert(rel, text);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn s02_50_the_committed_schemas_are_the_generated_ones() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let generated: BTreeMap<String, String> = forge_packs::schemas()
        .into_iter()
        .map(|(name, schema)| {
            let text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
            (format!("{name}.schema.json"), format!("{text}\n"))
        })
        .collect();
    let committed = committed(&dir);
    if committed == generated {
        return;
    }
    let _ = std::fs::remove_dir_all(&dir);
    for (name, text) in &generated {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().expect("a file has a parent")).expect("schemas/ is writable");
        std::fs::write(&file, text).expect("schemas/ is writable");
    }
    panic!("schemas/ was not the generated schemas; they are now written there: commit them");
}

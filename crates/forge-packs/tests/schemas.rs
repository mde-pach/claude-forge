//! 02.50: the repository's `schemas/` holds exactly the JSON Schema of every file kind and engine data name, as the
//! loader's types generate them. When they differ this test writes the generated ones there and fails: commit them.

use std::collections::BTreeMap;
use std::path::PathBuf;

#[test]
fn s02_50_the_committed_schemas_are_the_generated_ones() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let generated: BTreeMap<String, Vec<u8>> = forge_packs::schemas()
        .into_iter()
        .map(|(name, schema)| {
            let text = serde_json::to_string_pretty(&schema).expect("a schema is JSON");
            (format!("{name}.schema.json"), format!("{text}\n").into_bytes())
        })
        .collect();
    if forge_tests::files::tree(&dir, &[]) == generated {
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

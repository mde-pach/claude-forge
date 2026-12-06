//! Writes every published JSON Schema (02.50): one per file kind as `<dir>/<kind>.schema.json`, one per engine data
//! name as `<dir>/data/<name>.schema.json`. The documentation site runs it to render its schema reference.
//!
//! `cargo run -p forge-packs --example schemas -- <dir>`

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("usage: schemas <dir>")?);
    for (name, schema) in forge_packs::schemas() {
        let file = dir.join(format!("{name}.schema.json"));
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&file, format!("{}\n", serde_json::to_string_pretty(&schema)?))?;
    }
    Ok(())
}

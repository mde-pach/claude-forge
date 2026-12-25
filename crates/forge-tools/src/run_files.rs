//! What Forge writes beside one run of an operation (06 Formats, "Runs"): the files it `prepares` in the run's scratch
//! directory.

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::relpath::ancestors;
use forge_packs::model::support::Operation;
use forge_packs::model::tool_findings::{KeptBlocks, Prepared};
use forge_sdk::SdkError;

/// The text of each file `op` has prepared for a run, by name: a text (a line naming the code, once per one of `codes`),
/// a data entry's value, or blocks of the project's file nearest to `unit` (a directory of the repository `root`): there
/// or above, as a tool's config is found (06.56).
pub fn prepared(op: &Operation, codes: &[String], (root, unit): (&Path, &str)) -> BTreeMap<String, String> {
    let text = |p: &Prepared| match p {
        Prepared::Text(t) => t.fill_lines(codes, |_, code| code.as_str().into()),
        Prepared::Data(d) => d.text.clone(),
        Prepared::Kept(KeptBlocks { from, keep }) => {
            let in_dir = |dir: &str| from.iter().find_map(|f| std::fs::read_to_string(root.join(dir).join(f)).ok());
            let file = ancestors(unit).find_map(in_dir);
            file.map(|text| kept_blocks(&text, keep)).unwrap_or_default()
        }
    };
    op.prepares.iter().map(|(name, p)| (name.clone(), text(p))).collect()
}

/// Makes the run's directory `scratch`, with `files` in it.
pub fn lay(scratch: &Path, files: &BTreeMap<String, String>) -> Result<(), SdkError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| SdkError::Io { path, source }
    };
    std::fs::create_dir_all(scratch).map_err(io(scratch))?;
    for (name, text) in files {
        let path = scratch.join(name);
        std::fs::write(&path, text).map_err(io(&path))?;
    }
    Ok(())
}

/// The top-level blocks of a YAML file whose key is one of `keep`, as written (a block: its key's line and the
/// indented, blank or comment lines after it).
fn kept_blocks(text: &str, keep: &[String]) -> String {
    let mut out = String::new();
    let mut kept = false;
    for line in text.split_inclusive('\n') {
        let top = !line.starts_with([' ', '\t', '#', '\n', '\r']) && !line.trim().is_empty();
        if top {
            let key = line.split_once(':').map_or("", |(k, _)| k.trim().trim_matches(['"', '\'']));
            kept = keep.iter().any(|k| k == key);
        }
        if kept {
            out.push_str(line);
        }
    }
    out
}

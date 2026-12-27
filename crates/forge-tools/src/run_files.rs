//! What Forge writes beside one run of an operation (06 Formats, "Runs"): the files it `prepares` in the run's scratch
//! directory.

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::lines::Traced;
use forge_core::relpath::upward;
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
            let names: Vec<&str> = from.iter().map(String::as_str).collect();
            let text = upward(unit, &names).find_map(|(_, _, file)| std::fs::read_to_string(root.join(file)).ok());
            let blocks = keep.of(&Traced::of(&text.unwrap_or_default()));
            blocks.into_iter().map(|block| block.text + "\n").collect()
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

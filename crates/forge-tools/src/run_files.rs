//! What Forge writes beside one run of an operation (06 Formats, "Runs"): the files it `prepares` in the run's scratch
//! directory.

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::lines::Traced;
use forge_packs::model::support::{Operation, Tool};
use forge_packs::model::tool_findings::{KeptBlocks, Prepared};
use forge_sdk::SdkError;

/// The text of each file `op` of `tool` has prepared for a run, by name: a text (a line naming the code, once per one of
/// `codes`), a data entry's value, or blocks of the project's configuration of the tool for `unit`, a directory of the
/// repository `root` (06.56).
pub fn prepared(
    (tool, op): (&Tool, &Operation),
    codes: &[String],
    (root, unit): (&Path, &str),
) -> BTreeMap<String, String> {
    let text = |p: &Prepared| match p {
        Prepared::Text(t) => t.fill_lines(codes, |_, code| Some(code?.as_str().into())),
        Prepared::Data(d) => d.text.clone(),
        Prepared::Kept(KeptBlocks { keep }) => {
            let config = crate::config::location(tool, root, unit);
            let text = config.and_then(|found| std::fs::read_to_string(root.join(found.file)).ok());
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

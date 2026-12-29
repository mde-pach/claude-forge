//! What Forge writes beside one run of an operation (06 Formats, "Runs"): the files it `prepares` in the run's scratch
//! directory.

use std::collections::BTreeMap;
use std::path::Path;

use forge_packs::model::support::Operation;
use forge_packs::model::tool_findings::Prepared;
use forge_sdk::SdkError;

/// The text of each file `op` has prepared for a run, by name: a text (a line naming the code, once per one of `codes`),
/// or a data entry's value.
pub fn prepared(op: &Operation, codes: &[String]) -> BTreeMap<String, String> {
    let text = |p: &Prepared| match p {
        Prepared::Text(t) => t.fill_lines(codes, |_, code| Some(code?.as_str().into())),
        Prepared::Data(d) => d.text.clone(),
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

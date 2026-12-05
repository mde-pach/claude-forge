//! Spec chapter 05: norms, capabilities and setups (spec/05-norms-capabilities-setups.md).
//!
//! One test per behaviour, named `s05_<M>_<slug>` after behaviour 05.M: norms in `norms`, capabilities in
//! `capabilities`, setups in `setups`.
//!
//! Not observable: none (every behaviour of chapter 05 is said of an output). What the selector is sent and what its
//! answers deliver are in `selection`, against the harness's loopback selector (`forge_tests::Selector`).

mod capabilities;
mod norms;
mod selection;
mod setups;

use std::fs;

use forge_tests::Project;

/// `forge apply --yes`, which must succeed: writes the plan's files and the record, accepts open setups.
#[track_caller]
fn apply(p: &Project) {
    p.forge(["apply", "--yes"]).success();
}

/// The norms files `.claude/rules/forge-<prefix>*.md`, sorted by name, as (name, content).
fn norms_files(p: &Project, prefix: &str) -> Vec<(String, String)> {
    let dir = p.path(".claude/rules");
    let mut files: Vec<(String, String)> = fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(&format!("forge-{prefix}")) && name.ends_with(".md"))
                .map(|name| {
                    let text = fs::read_to_string(dir.join(&name)).unwrap_or_default();
                    (name, text)
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// The defaults line (05, Definitions).
const DEFAULTS_LINE: &str = "These are this project's defaults. When the task or the user explicitly asks for something different, do what they ask and point out the conflict; never override an explicit instruction with these defaults.";

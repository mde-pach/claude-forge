//! What Forge sees in a repository, from its content only (never from machine state):
//!
//! - [`facts`]: the root and each workspace package — declared dependencies with their
//!   resolved versions ([`deps`], [`locks`]), the files of each, whether it publishes a
//!   library, and named facts ([`signals`]: `python.pm`, `js.pm` …) for `when:` conditions.
//!   What each reads is ecosystem data (`ecosystem.yaml` in the packs,
//!   [`forge_packs::ecosystem`]); this crate holds the evaluators and the format readers;
//! - [`activate`]: the active packs and why;
//! - [`place`]: where tools are configured, where packs and rules apply, where checks run;
//! - [`roles`]: file roles' effective patterns (tool configs, forge.yaml);
//! - [`compose`]: compose files' third-party services (images that are not dependencies:
//!   [`compose::is_non_dependency_image`]) and whether tests use Testcontainers.

pub mod activate;
pub mod compose;
pub mod deps;
pub mod facts;
pub mod locks;
pub mod place;
pub mod roles;
pub mod signals;
pub mod tools;
pub mod when;

pub use forge_packs::jsonc;
pub use forge_packs::version as versions;

use std::path::{Path, PathBuf};
use std::process::Command;

pub use activate::{Activation, PackStatus, active_packs, detect_anywhere, detect_pack};
pub use facts::{DepFacts, DetectError, ProjectFacts, read_project_facts};
pub use place::{CheckPlace, Site};
pub use when::when_holds;

/// The repository's files: tracked and untracked, not ignored (`git ls-files`), that exist.
pub fn list_repo_files(repo: &Path) -> Vec<String> {
    let out = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(repo)
        .output();
    let Some(out) = out.ok().filter(|o| o.status.success()) else {
        return Vec::new();
    };
    let mut seen = std::collections::BTreeSet::new();
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| !f.is_empty() && repo.join(f).exists())
        .filter(|f| seen.insert(f.to_string()))
        .map(str::to_owned)
        .collect()
}

/// The top of the git working tree holding `cwd`.
pub fn git_toplevel(cwd: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then(|| PathBuf::from(s))
}

//! What resolution needs to know about the unit a tool runs in: a port, implemented by the project facts
//! (forge-model), so forge-tools decides nothing about ecosystems, package managers or conditions itself.

use std::path::{Path, PathBuf};

use forge_core::version::Version;
use forge_packs::model::condition::{Condition, Run};

use forge_packs::model::support::Tool;

/// One unit of the repository (the root or a workspace package), as resolution sees it (spec 06 "Unit").
pub trait UnitView {
    /// The repository root (absolute).
    fn root(&self) -> &Path;

    /// The unit's repository-relative directory (`""` for the root): with the tool, the key of a resolution.
    fn dir(&self) -> &str;

    /// The `bin` directories of the unit's ecosystem environments, then of the units above it up to the root
    /// (06.17), in that order. Only directories inside the repository.
    fn environment_bins(&self) -> Vec<PathBuf>;

    /// The words that launch the tool's declared package through the unit's package manager (`uv run -q --frozen
    /// ruff`, 06.18), for the `runtime` a source names (06.21); `None` when the unit does not declare the package,
    /// or its manager has no `tool_runs` entry.
    fn launch(&self, tool: &Tool, runtime: Option<&str>) -> Option<Vec<String>>;

    /// Whether a run-time condition holds in the unit (a substitute's `when`, a reader's `when`).
    fn holds(&self, when: &Condition<Run>) -> bool;

    /// The version in the manifest of the installed package that holds `real_exe` (06.15), read with the
    /// ecosystem's `installed` description; `None` when none is found.
    fn manifest_version(&self, tool: &Tool, real_exe: &Path) -> Option<Version>;
}

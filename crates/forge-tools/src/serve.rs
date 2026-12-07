//! What forge-services needs to start a tool's server: which of the `serve` section's launch candidates (typed in
//! forge-packs, checked at load) is available (06.120, 06.123). Supervision, fingerprints and logs are
//! forge-services' own.

use std::path::{Path, PathBuf};

use forge_core::glob::{Dialect, Glob, Hidden};
use forge_core::ids::ToolId;
use forge_core::platform::Platform;
use forge_core::version::Version;
pub use forge_packs::model::tool_serve::{Candidate, Names, PackageVersion};

use crate::resolve::{ResolvedTool, ToolResolver, ToolTable, Unavailable};
use crate::unit::UnitView;

/// How an available candidate is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launchable {
    /// Run this resolved tool (its argv), or name this file of its install.
    Tool {
        /// The tool.
        resolved: ResolvedTool,
        /// The install file, when the candidate names one.
        file: Option<PathBuf>,
    },
    /// This file.
    File(PathBuf),
    /// This script, run by the resolved runtime.
    Script {
        /// The runtime.
        runtime: ResolvedTool,
        /// The script.
        script: PathBuf,
    },
}

/// What choosing a candidate needs from the world around the unit.
pub struct LaunchContext<'a, 'w> {
    /// The run's tool table.
    pub table: &'a mut ToolTable,
    /// The resolver.
    pub resolver: &'a ToolResolver<'w>,
    /// The unit.
    pub unit: &'a dyn UnitView,
    /// The machine.
    pub platform: Platform,
    /// The directory a package's files are under (`node_modules/<package>`), for native and script candidates.
    pub package_dir: Option<&'a Path>,
    /// The installed version of a package, by ecosystem and name.
    pub installed: &'a dyn Fn(&str, &str) -> Option<Version>,
    /// The runtime tools that may run a script (`runtimes`).
    pub runtimes: &'a [ToolId],
}

/// Why no candidate is available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoLaunch {
    /// A tool candidate's tool is unavailable (its reason gives the note, 06.120).
    Unavailable(Unavailable),
    /// No candidate is available: the server's `missing` text applies.
    Missing,
}

/// The first existing file under `base` matching `pattern`, a relative path whose segments are globs of one name
/// each (`forge_core::glob`, hidden names included). Matches are tried in name order, so the choice is the same on
/// every machine.
fn first_match(base: &Path, pattern: &str) -> Option<PathBuf> {
    let dialect = Dialect { hidden: Hidden::Matched };
    let mut found = vec![base.to_path_buf()];
    for seg in pattern.split('/').filter(|s| !s.is_empty() && *s != ".") {
        let glob = Glob::new(seg, dialect).ok()?;
        let mut next = Vec::new();
        for dir in &found {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut names: Vec<String> =
                entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| glob.is_match(n)).collect();
            names.sort();
            next.extend(names.into_iter().map(|n| dir.join(n)));
        }
        found = next;
    }
    found.into_iter().find(|p| p.exists())
}

/// The first available candidate, in order (06.123). A candidate's file may hold globs (expanded under its base,
/// first match in name order). A tool candidate's unavailability is kept, so the server
/// fails with that reason's note when nothing else is available.
pub fn choose(candidates: &[Candidate], cx: &mut LaunchContext<'_, '_>) -> Result<Launchable, NoLaunch> {
    let mut unavailable: Option<Unavailable> = None;
    for c in candidates {
        let found = match c {
            Candidate::Tool { tool, file } => match cx.table.resolve(cx.resolver, cx.unit, tool).clone() {
                Ok(resolved) => in_install(resolved, file.as_deref()),
                Err(u) => {
                    unavailable.get_or_insert(u);
                    None
                }
            },
            Candidate::Project { path, version } => {
                let holds = version.as_ref().is_none_or(|v| v.holds((cx.installed)(&v.ecosystem, &v.package).as_ref()));
                holds.then(|| first_match(cx.unit.root(), path)).flatten().map(Launchable::File)
            }
            Candidate::Native { native, platforms, arches } => {
                native_file(cx, native, platforms.as_ref(), arches.as_ref()).map(Launchable::File)
            }
            Candidate::Script { script } => script_run(cx, script),
        };
        if let Some(launchable) = found {
            return Ok(launchable);
        }
    }
    Err(unavailable.map_or(NoLaunch::Missing, NoLaunch::Unavailable))
}

/// A tool candidate's launch: the tool, with the file of its install the candidate names (none when no file
/// matches).
fn in_install(resolved: ResolvedTool, file: Option<&str>) -> Option<Launchable> {
    let file = match file {
        Some(f) => Some(resolved.install.as_deref().and_then(|d| first_match(d, f))?),
        None => None,
    };
    Some(Launchable::Tool { resolved, file })
}

/// A native candidate's file for this machine, under the package's directory.
fn native_file(
    cx: &LaunchContext<'_, '_>,
    native: &str,
    platforms: Option<&Names>,
    arches: Option<&Names>,
) -> Option<PathBuf> {
    let (os, arch) = (cx.platform.os_name(), cx.platform.arch_name());
    let platform = platforms.map_or(Some(os), |n| n.release_name(os))?;
    let arch = arches.map_or(Some(arch), |n| n.release_name(arch))?;
    first_match(cx.package_dir?, &forge_core::template::fill(native, &[("platform", platform), ("arch", arch)]))
}

/// A script candidate's launch: the package's script, run by the first runtime that resolves.
fn script_run(cx: &mut LaunchContext<'_, '_>, script: &str) -> Option<Launchable> {
    let script = first_match(cx.package_dir?, script)?;
    let runtime = cx.runtimes.iter().find_map(|rt| cx.table.resolve(cx.resolver, cx.unit, rt).clone().ok())?;
    Some(Launchable::Script { runtime, script })
}

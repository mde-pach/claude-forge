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

fn install_dir(resolved: &ResolvedTool) -> Option<PathBuf> {
    let exe = PathBuf::from(resolved.argv.first()?);
    let real = std::fs::canonicalize(&exe).unwrap_or(exe);
    // `<install>/bin/<exe>` or `<install>/<exe>`.
    let parent = real.parent()?;
    Some(if parent.file_name().is_some_and(|n| n == "bin") {
        parent.parent()?.to_path_buf()
    } else {
        parent.to_path_buf()
    })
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
        match c {
            Candidate::Tool { tool, file } => match cx.table.resolve(cx.resolver, cx.unit, tool).clone() {
                Ok(resolved) => {
                    let Some(f) = file else {
                        return Ok(Launchable::Tool { resolved, file: None });
                    };
                    if let Some(p) = install_dir(&resolved).and_then(|d| first_match(&d, f)) {
                        return Ok(Launchable::Tool { resolved, file: Some(p) });
                    }
                }
                Err(u) => {
                    unavailable.get_or_insert(u);
                }
            },
            Candidate::Project { path, version } => {
                let holds = version.as_ref().is_none_or(|v| v.holds((cx.installed)(&v.ecosystem, &v.package).as_ref()));
                if holds && let Some(p) = first_match(cx.unit.root(), path) {
                    return Ok(Launchable::File(p));
                }
            }
            Candidate::Native { native, platforms, arches } => {
                let os = cx.platform.os_name();
                let arch = cx.platform.arch_name();
                let pos = platforms.as_ref().map_or(Some(os), |n| n.release_name(os));
                let arc = arches.as_ref().map_or(Some(arch), |n| n.release_name(arch));
                let (Some(pos), Some(arc), Some(dir)) = (pos, arc, cx.package_dir) else {
                    continue;
                };
                let file = forge_core::template::fill(native, &[("platform", pos), ("arch", arc)]);
                if let Some(p) = first_match(dir, &file) {
                    return Ok(Launchable::File(p));
                }
            }
            Candidate::Script { script } => {
                let Some(dir) = cx.package_dir else { continue };
                let Some(p) = first_match(dir, script) else {
                    continue;
                };
                for rt in cx.runtimes {
                    if let Ok(runtime) = cx.table.resolve(cx.resolver, cx.unit, rt).clone() {
                        return Ok(Launchable::Script { runtime, script: p });
                    }
                }
            }
        }
    }
    Err(unavailable.map_or(NoLaunch::Missing, NoLaunch::Unavailable))
}

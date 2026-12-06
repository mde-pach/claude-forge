//! What forge-services needs to start a tool's server: the `serve` section's launch candidates, typed, and which
//! one is available (06.120, 06.123). Supervision, fingerprints and logs are forge-services' own.

use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::platform::Platform;
use forge_core::version::Version;
use serde::Deserialize;
use serde_json::Value;

use crate::resolve::{ResolvedTool, ToolResolver, ToolTable, Unavailable};
use crate::spec::SpecError;
use crate::unit::UnitView;

#[derive(Deserialize)]
#[serde(untagged)]
enum CandidateWire {
    Tool {
        tool: String,
        file: Option<String>,
    },
    Project {
        project: String,
        version: Option<PackageVersion>,
    },
    Native {
        native: String,
        platforms: Option<Value>,
        arches: Option<Value>,
    },
    Script {
        script: String,
    },
}

/// A version condition on a project's installed package.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PackageVersion {
    /// The ecosystem.
    pub ecosystem: String,
    /// The package.
    pub package: String,
    /// The lowest major.
    pub min: Option<u64>,
    /// The highest major.
    pub max: Option<u64>,
    /// Whether the condition also holds when the package is not installed.
    #[serde(default)]
    pub absent: bool,
}

impl PackageVersion {
    /// Whether the condition holds on the installed version.
    pub fn holds(&self, installed: Option<&Version>) -> bool {
        match installed {
            None => self.absent,
            Some(v) => {
                let major = v.major();
                self.min.is_none_or(|m| major >= m) && self.max.is_none_or(|m| major <= m)
            }
        }
    }
}

/// Platform or architecture names a native candidate supports, as Forge names them, each with the release's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names(pub Vec<(String, String)>);

impl Names {
    fn parse(v: Option<Value>) -> Option<Names> {
        match v? {
            Value::Array(a) => Some(Names(
                a.into_iter()
                    .filter_map(|x| x.as_str().map(|s| (s.to_owned(), s.to_owned())))
                    .collect(),
            )),
            Value::Object(m) => Some(Names(
                m.into_iter()
                    .filter_map(|(k, x)| x.as_str().map(|s| (k, s.to_owned())))
                    .collect(),
            )),
            _ => None,
        }
    }

    /// The release's name for Forge's `name`, if supported.
    pub fn release_name(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// One way to obtain a file or command a server needs (06.123).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Candidate {
    /// A tool Forge resolves, and optionally a file of its install.
    Tool {
        /// The tool.
        tool: ToolId,
        /// A file relative to the install directory.
        file: Option<String>,
    },
    /// A file of the project (repository-relative, under the unit), with a condition on an installed package.
    Project {
        /// The file.
        path: String,
        /// The condition.
        version: Option<PackageVersion>,
    },
    /// A native binary of a package, on the platforms it supports.
    Native {
        /// The file template (`{platform}`, `{arch}`).
        native: String,
        /// Supported platforms.
        platforms: Option<Names>,
        /// Supported architectures.
        arches: Option<Names>,
    },
    /// A package's script, run by a runtime tool.
    Script {
        /// The script file.
        script: String,
    },
}

impl Candidate {
    /// Typed candidates from a validated list (`run`, `paths.<name>.candidates`).
    pub fn parse_list(tool: &ToolId, v: &Value) -> Result<Vec<Candidate>, SpecError> {
        let err = |why: String| SpecError {
            tool: tool.clone(),
            section: "serve",
            why,
        };
        let wires: Vec<CandidateWire> =
            serde_json::from_value(v.clone()).map_err(|e| err(e.to_string()))?;
        wires
            .into_iter()
            .map(|w| {
                Ok(match w {
                    CandidateWire::Tool { tool: t, file } => Candidate::Tool {
                        tool: ToolId::parse(&t).map_err(|e| err(e.to_string()))?,
                        file,
                    },
                    CandidateWire::Project { project, version } => Candidate::Project {
                        path: project,
                        version,
                    },
                    CandidateWire::Native {
                        native,
                        platforms,
                        arches,
                    } => Candidate::Native {
                        native,
                        platforms: Names::parse(platforms),
                        arches: Names::parse(arches),
                    },
                    CandidateWire::Script { script } => Candidate::Script { script },
                })
            })
            .collect()
    }
}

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

/// The first existing file under `base` matching `pattern`, a relative path whose segments may hold `*` (any run of
/// characters within one name). Matches are tried in name order, so the choice is the same on every machine.
fn first_match(base: &Path, pattern: &str) -> Option<PathBuf> {
    let segments: Vec<&str> = pattern
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    let mut found = vec![base.to_path_buf()];
    for seg in segments {
        let mut next = Vec::new();
        for dir in &found {
            if !seg.contains('*') {
                next.push(dir.join(seg));
                continue;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| wildcard(seg, n))
                .collect();
            names.sort();
            next.extend(names.into_iter().map(|n| dir.join(n)));
        }
        found = next;
    }
    found.into_iter().find(|p| p.exists())
}

/// Whether `name` matches `pattern`, where `*` stands for any run of characters.
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// The first available candidate, in order (06.123). A candidate's file may hold `*` globs (expanded under its base,
/// first match in name order). A tool candidate's unavailability is kept, so the server
/// fails with that reason's note when nothing else is available.
pub fn choose(
    candidates: &[Candidate],
    cx: &mut LaunchContext<'_, '_>,
) -> Result<Launchable, NoLaunch> {
    let mut unavailable: Option<Unavailable> = None;
    for c in candidates {
        match c {
            Candidate::Tool { tool, file } => {
                match cx.table.resolve(cx.resolver, cx.unit, tool).clone() {
                    Ok(resolved) => {
                        let Some(f) = file else {
                            return Ok(Launchable::Tool {
                                resolved,
                                file: None,
                            });
                        };
                        if let Some(p) = install_dir(&resolved).and_then(|d| first_match(&d, f)) {
                            return Ok(Launchable::Tool {
                                resolved,
                                file: Some(p),
                            });
                        }
                    }
                    Err(u) => {
                        unavailable.get_or_insert(u);
                    }
                }
            }
            Candidate::Project { path, version } => {
                let holds = version
                    .as_ref()
                    .is_none_or(|v| v.holds((cx.installed)(&v.ecosystem, &v.package).as_ref()));
                if holds && let Some(p) = first_match(cx.unit.root(), path) {
                    return Ok(Launchable::File(p));
                }
            }
            Candidate::Native {
                native,
                platforms,
                arches,
            } => {
                let os = cx.platform.os_name();
                let arch = cx.platform.arch_name();
                let pos = platforms.as_ref().map_or(Some(os), |n| n.release_name(os));
                let arc = arches.as_ref().map_or(Some(arch), |n| n.release_name(arch));
                let (Some(pos), Some(arc), Some(dir)) = (pos, arc, cx.package_dir) else {
                    continue;
                };
                let file = crate::provision::fill(native, &[("platform", pos), ("arch", arc)]);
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

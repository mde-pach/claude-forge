//! Where a tool's executable is looked for in a unit: its sources in order (06.17–06.25).

use std::path::PathBuf;

use forge_core::fs::is_executable;
use forge_core::ids::ToolId;
use forge_core::relpath::upward;
use forge_core::version::Version;
use forge_packs::model::environment::LaunchHole;
use forge_packs::model::support::{Source, Tool};
use forge_sdk::action::Downloads;

use super::{Provenance, ToolTable, Unavailable};
use crate::provision::{Pin, ProvisionError};
use crate::unit::{UnitView, environments_of};
use crate::versions::Printed;

/// An executable a source yielded, before its version is known.
pub(super) struct Found {
    pub(super) argv: Vec<String>,
    pub(super) exe: PathBuf,
    pub(super) provenance: Provenance,
    /// The version, when the source already knows it (a pin, a pin on the path).
    pub(super) version: Option<Version>,
}

impl Found {
    /// The executable `exe`, run as itself.
    fn at(exe: PathBuf, provenance: Provenance, version: Option<Version>) -> Found {
        Found { argv: vec![exe.to_string_lossy().into_owned()], exe, provenance, version }
    }
}

/// What the sources gave.
pub(super) enum Search {
    Found(Found),
    Missing { looked: Vec<Provenance>, pin_missing: Option<Unavailable> },
    Failed(Unavailable),
}

impl Search {
    /// What was found, or why nothing was for the tool labelled `label`.
    pub(super) fn found(self, label: &str) -> Result<Found, Unavailable> {
        match self {
            Search::Found(f) => Ok(f),
            Search::Failed(u) | Search::Missing { pin_missing: Some(u), .. } => Err(u),
            Search::Missing { looked, pin_missing: None } => {
                Err(Unavailable::NotInstalled { label: label.to_owned(), looked })
            }
        }
    }
}

impl ToolTable<'_> {
    /// The pin's executable: installed, else installed now when the network is allowed (06.24).
    pub(super) fn pin_exe(&self, pin: &Pin) -> Option<PathBuf> {
        self.provisioner.ensure(pin).ok()
    }

    fn on_path(&self, spec: &Tool) -> Option<PathBuf> {
        spec.programs.iter().find_map(|n| self.search_path().find(n))
    }

    /// The launch words with their program at its resolved path when the program is a Forge tool (06.18): that
    /// tool's one resolution in the unit (06.11), else its pin when its own sources do not name it (a pinned source
    /// already tried it), else `None`; a launcher leading back to the tool is refused at load (06.18). Its pin is
    /// never exposed (06.102); a program that is no Forge tool stays a word looked up on the search path.
    fn launch_words(&self, unit: &dyn UnitView, spec: &Tool, mut argv: Vec<String>) -> Option<Vec<String>> {
        let Ok(program) = ToolId::parse(&argv[0]) else {
            return Some(argv);
        };
        let Some(launcher) = self.catalog.tool(&program).filter(|l| l.id != spec.id) else {
            return Some(argv);
        };
        let words = match self.resolve(unit, &program) {
            Ok(t) => t.argv,
            Err(_) if !launcher.is_pinned() => {
                vec![self.pin_exe(launcher.pin.as_ref()?)?.to_string_lossy().into_owned()]
            }
            Err(_) => return None,
        };
        argv.splice(0..1, words);
        Some(argv)
    }

    /// `declared_missing`: set when the project's entry found nothing in a unit that declares the tool (06.20).
    pub(super) fn search(&self, unit: &dyn UnitView, spec: &Tool, declared_missing: &mut Option<String>) -> Search {
        let mut looked = Vec::new();
        let mut pin_missing = None;
        for source in &spec.sources {
            let searched = match source {
                Source::Project => {
                    looked.push(Provenance::Repo);
                    let found = Self::in_repository(unit, spec).or_else(|| self.in_environment(unit, spec));
                    if found.is_none() && unit.declares(spec) {
                        *declared_missing = Some(Self::declared_missing(unit, spec));
                    }
                    found.map(Search::Found)
                }
                Source::Pinned => {
                    looked.push(Provenance::Pin);
                    spec.pin.as_ref().and_then(|pin| self.pin_search(spec, pin, &mut pin_missing))
                }
                Source::Path => {
                    looked.push(Provenance::Machine);
                    self.on_path(spec).map(|exe| {
                        let from_forge = exe.starts_with(self.home().path_root());
                        Search::Found(Found::at(
                            exe,
                            if from_forge { Provenance::Pin } else { Provenance::Machine },
                            None,
                        ))
                    })
                }
            };
            if let Some(s) = searched {
                return s;
            }
        }
        looked.dedup();
        Search::Missing { looked, pin_missing }
    }

    /// The tool's program that is a file of the repository, in the unit or the nearest directory above it (06.171).
    fn in_repository(unit: &dyn UnitView, spec: &Tool) -> Option<Found> {
        let names: Vec<&str> = spec.in_repository.iter().map(String::as_str).collect();
        let exe = upward(unit.dir(), &names).map(|(_, _, p)| unit.root().join(p)).find(|p| is_executable(p))?;
        Some(Found::at(exe, Provenance::Repo, None))
    }

    /// The tool in the unit's environment (06.17), or run by its `launch` (06.18).
    fn in_environment(&self, unit: &dyn UnitView, spec: &Tool) -> Option<Found> {
        let names = &spec.programs;
        let first = names.first().map_or(spec.id.as_str(), String::as_str);
        for env in environments_of(unit, spec) {
            let installed = env.bin.as_ref().and_then(|d| names.iter().map(|n| d.join(n)).find(|p| is_executable(p)));
            let runs = env.runs_on.as_ref().is_none_or(|on| spec.runs_on.is_empty() || spec.runs_on.contains(on));
            if let Some(launch) = env.launch.as_ref().filter(|_| runs)
                && (installed.is_some() || (env.bin.is_none() && unit.declares(spec)))
            {
                let words = launch.iter().map(|w| w.fill(|LaunchHole::Program| first.into())).collect();
                if let Some(argv) = self.launch_words(unit, spec, words) {
                    return Some(Found {
                        exe: PathBuf::from(&argv[0]),
                        argv,
                        provenance: Provenance::Launcher,
                        version: None,
                    });
                }
            }
            if let Some(exe) = installed {
                let provenance = if env.inside { Provenance::Repo } else { Provenance::Environment };
                return Some(Found::at(exe, provenance, None));
            }
        }
        None
    }

    /// The first half of 06.20's note: where the declared tool was looked for.
    fn declared_missing(unit: &dyn UnitView, spec: &Tool) -> String {
        match environments_of(unit, spec).first() {
            Some(env) => format!(
                "the project declares {} but its environment ({}) does not have it",
                spec.id,
                env.place(unit.root())
            ),
            None => format!("the project declares {} but no environment of it was found", spec.id),
        }
    }

    /// The tool's pin: installed (installed now when the network is allowed); offline, a copy on the search path
    /// that reports exactly the pin (06.24, 06.25). `None` when there is neither, why kept in `pin_missing`.
    fn pin_search(&self, spec: &Tool, pin: &Pin, pin_missing: &mut Option<Unavailable>) -> Option<Search> {
        let failed = match self.provisioner.ensure(pin) {
            Ok(exe) => return Some(Search::Found(Self::pinned(pin, exe, Provenance::Pin))),
            Err(e) if self.downloads() == Downloads::Allowed => {
                return Some(Search::Failed(Unavailable::from_provision(pin, &e, self.platform)));
            }
            Err(ProvisionError::Remembered(f)) => Some(f),
            Err(_) => None,
        };
        let on_path = self.on_path(spec).map(|exe| {
            let v = match self.ask_cached(spec, &exe, &[exe.to_string_lossy().into_owned()]) {
                Ok(Printed::Version(version)) => Some(version),
                Ok(Printed::Nothing) | Err(_) => None,
            };
            (exe, v)
        });
        if let Some((exe, Some(v))) = &on_path
            && v == pin.version.version()
        {
            return Some(Search::Found(Found::at(exe.clone(), Provenance::PinOnPath, Some(v.clone()))));
        }
        if let Some(failure) = failed {
            return Some(Search::Failed(Unavailable::InstallFailed { tool: pin.tool.clone(), failure }));
        }
        pin_missing.get_or_insert(Unavailable::PinMissing {
            tool: pin.tool.clone(),
            pin: pin.version.clone(),
            on_path: on_path.and_then(|(exe, v)| Some((exe, v?.to_string()))),
        });
        None
    }

    pub(super) fn pinned(pin: &Pin, exe: PathBuf, provenance: Provenance) -> Found {
        Found::at(exe, provenance, Some(pin.version.version().clone()))
    }
}

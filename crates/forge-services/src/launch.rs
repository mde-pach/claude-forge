//! Resolving what a server runs: launch candidates through the tool table, under the invocation's downloads
//! (06.120, 06.123). forge-tools decides which candidate is available; this turns it into a command line, or into
//! the note that says why there is none.

use std::collections::BTreeMap;
use std::path::PathBuf;

use forge_core::ids::{EcosystemId, ToolId};
use forge_core::platform::Platform;
use forge_core::template::Template;
use forge_core::version::Version;
use forge_packs::model::tool_provision::VersionHole;
use forge_tools::serve::{Candidate, LaunchContext, Launchable, NoLaunch, choose};
use forge_tools::{ToolTable, UnitView};
use serde_json::{Value, json};

/// How tools and the project's packages are found while a server's configuration is prepared.
pub struct Resolution<'a, 'w> {
    /// The Project's tool table.
    pub table: &'a ToolTable<'w>,
    /// The unit.
    pub unit: &'a dyn UnitView,
    /// The machine.
    pub platform: Platform,
    /// The installed version of a package, by ecosystem and name.
    pub installed: &'a dyn Fn(&EcosystemId, &str) -> Option<Version>,
    /// The directory of an installed package's files, by ecosystem and name (`node_modules/<name>`).
    pub package_dir: &'a dyn Fn(&EcosystemId, &str) -> Option<PathBuf>,
}

/// The package a server's candidates are relative to, when it has one.
#[derive(Debug, Clone, Default)]
pub struct Package {
    /// Its installed version.
    pub installed: Option<Version>,
    /// Its directory.
    pub dir: Option<PathBuf>,
}

impl Resolution<'_, '_> {
    /// The first available of `candidates` (06.123).
    pub fn choose(
        &mut self,
        candidates: &[Candidate],
        package: &Package,
        runtimes: &[ToolId],
    ) -> Result<Launchable, NoLaunch> {
        let mut cx = LaunchContext {
            table: self.table,
            unit: self.unit,
            platform: self.platform,
            package_dir: package.dir.as_deref(),
            installed: self.installed,
            runtimes,
        };
        choose(candidates, &mut cx)
    }

    /// The variables `launchable`'s tool is launched with (06.44).
    pub fn env(&self, launchable: &Launchable) -> BTreeMap<String, String> {
        match launchable {
            Launchable::Tool { resolved, .. } => {
                self.table.specs().get(&resolved.tool).map(|spec| spec.env.clone()).unwrap_or_default()
            }
            Launchable::File(_) | Launchable::Script { .. } => BTreeMap::new(),
        }
    }
}

/// The command line of an available candidate, then `args`; and the version it resolved (for the fingerprint).
pub fn command_of(launchable: &Launchable, args: &[String]) -> (Vec<String>, Value) {
    let (mut cmd, version) = match launchable {
        Launchable::Tool { resolved, file: None } => {
            (resolved.argv.clone(), json!(resolved.version.as_ref().map(ToString::to_string)))
        }
        Launchable::Tool { resolved, file: Some(f) } => {
            (vec![f.to_string_lossy().into_owned()], json!(resolved.version.as_ref().map(ToString::to_string)))
        }
        Launchable::File(p) => (vec![p.to_string_lossy().into_owned()], Value::Null),
        Launchable::Script { runtime, script } => {
            let mut c = runtime.argv.clone();
            c.push(script.to_string_lossy().into_owned());
            (c, json!(runtime.version.as_ref().map(ToString::to_string)))
        }
    };
    cmd.extend(args.iter().cloned());
    (cmd, version)
}

/// The one path an available candidate names (a server's `paths` entry): the file, or the tool's executable.
pub fn path_of(launchable: &Launchable) -> String {
    match launchable {
        Launchable::Tool { file: Some(f), .. } | Launchable::File(f) => f.to_string_lossy().into_owned(),
        Launchable::Tool { resolved, file: None } => resolved.argv.first().cloned().unwrap_or_default(),
        Launchable::Script { script, .. } => script.to_string_lossy().into_owned(),
    }
}

/// `missing` for the installed `version`.
pub fn missing(missing: &Template<VersionHole>, version: Option<&Version>) -> String {
    missing.fill(|VersionHole::Version| version.map(ToString::to_string).unwrap_or_default().into())
}

/// Why no candidate is available, said as its note: the unavailable tool's reason, or what the candidates' `says`
/// gives for the installed `version`.
pub fn unavailable(no: NoLaunch, says: Option<&Template<VersionHole>>, version: Option<&Version>) -> String {
    match no {
        NoLaunch::Unavailable(u) => u.to_string(),
        NoLaunch::Missing => {
            says.map_or_else(|| "no launch candidate is available".to_owned(), |says| missing(says, version))
        }
    }
}

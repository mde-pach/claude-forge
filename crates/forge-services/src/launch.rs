//! Resolving what a server runs: launch candidates through the tool table, under the invocation's network policy
//! (06.120, 06.123). forge-tools decides which candidate is available; this turns it into a command line, or into
//! the note that says why there is none.

use std::path::PathBuf;

use forge_core::ids::ToolId;
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_tools::serve::{Candidate, LaunchContext, Launchable, NoLaunch, choose};
use forge_tools::{ToolResolver, ToolTable, UnitView};
use serde::Deserialize;
use serde_json::{Value, json};

/// How tools and the project's packages are found while a server's configuration is prepared.
pub struct Resolution<'a, 'w> {
    /// The run's tool table.
    pub table: &'a mut ToolTable,
    /// The resolver (under the invocation's network policy).
    pub resolver: &'a ToolResolver<'w>,
    /// The unit.
    pub unit: &'a dyn UnitView,
    /// The machine.
    pub platform: Platform,
    /// The installed version of a package, by ecosystem and name.
    pub installed: &'a dyn Fn(&str, &str) -> Option<Version>,
    /// The directory of an installed package's files, by ecosystem and name (`node_modules/<name>`).
    pub package_dir: &'a dyn Fn(&str, &str) -> Option<PathBuf>,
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
            table: &mut *self.table,
            resolver: self.resolver,
            unit: self.unit,
            platform: self.platform,
            package_dir: package.dir.as_deref(),
            installed: self.installed,
            runtimes,
        };
        choose(candidates, &mut cx)
    }

    /// The candidates of a list the tool file's load checked, typed.
    pub fn candidates(tool: &ToolId, list: Option<&Value>) -> Result<Vec<Candidate>, String> {
        Vec::<Candidate>::deserialize(list.unwrap_or(&Value::Null))
            .map_err(|e| format!("invalid tool: {tool}: serve: {e}"))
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

/// The one path an available candidate names (a hub `paths` entry): the file, or the tool's executable.
pub fn path_of(launchable: &Launchable) -> String {
    match launchable {
        Launchable::Tool { file: Some(f), .. } | Launchable::File(f) => f.to_string_lossy().into_owned(),
        Launchable::Tool { resolved, file: None } => resolved.argv.first().cloned().unwrap_or_default(),
        Launchable::Script { script, .. } => script.to_string_lossy().into_owned(),
    }
}

/// Why no candidate is available, said as its note: the unavailable tool's reason, or `missing` with `{version}`
/// filled.
pub fn unavailable(no: NoLaunch, missing: &str, version: Option<&Version>) -> String {
    match no {
        NoLaunch::Unavailable(u) => u.to_string(),
        NoLaunch::Missing if missing.is_empty() => "no launch candidate is available".to_owned(),
        NoLaunch::Missing => {
            forge_core::template::fill(missing, &[("version", &version.map(ToString::to_string).unwrap_or_default())])
        }
    }
}

/// A string field of a validated section.
pub(crate) fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// A list of strings of a validated section.
pub(crate) fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// `{name}` placeholders of `template` filled from `values`; unknown ones kept.
pub(crate) fn fill(template: &str, values: &[(String, String)]) -> String {
    forge_core::template::render(template, |n| values.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()))
}

/// [`fill`] through every string of a JSON value.
pub(crate) fn fill_json(v: &Value, values: &[(String, String)]) -> Value {
    match v {
        Value::String(s) => Value::String(fill(s, values)),
        Value::Array(a) => Value::Array(a.iter().map(|x| fill_json(x, values)).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), fill_json(x, values))).collect()),
        x => x.clone(),
    }
}

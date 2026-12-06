//! `tflint`: the pinned tflint in each directory of the run's `.tf` / `.tofu` files, with a config of Forge's own
//! (the data `tflint`: a project's `.tflint.hcl` cannot disable rules), plus each pinned provider ruleset whose
//! provider the directory's `.terraform.lock.hcl` lists. The rulesets are declared tools laid out where tflint
//! looks for an installed plugin (the config's `plugin_dir`; no `tflint --init`, which asks GitHub's API). The
//! tool file's `lint` operation runs it and its reader reads it: every issue counts, whatever its severity; a
//! file tflint cannot parse is reported at its line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_sdk::action::{ActionResponse, Attribution, Location, Nowhere};
use forge_sdk::tools::{RunDir, ToolCall};
use forge_sdk::{Registry, kind};
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{ancestors, dir_of, join};
use crate::support::{Answer, Call, ExtError, candidate, respond};

/// The data the code reads.
const DATA: &str = "tflint";

/// The tool.
const TFLINT: &str = "tflint";

/// The lock file Terraform and OpenTofu write in a module's directory.
const LOCK: &str = ".terraform.lock.hcl";

/// Registers `tflint`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("tflint", |req, ports| respond(req, ports, check)).data::<TflintData>(DATA);
}

/// `data/tflint.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TflintData {
    /// Forge's own config, before the provider rulesets.
    config: String,
    /// The provider rulesets Forge pins: by the provider a lock file names (`hashicorp/<provider>`), the declared
    /// tool that is its ruleset.
    rulesets: BTreeMap<String, String>,
    /// A lock file's line naming the provider (`{provider}`), as a regular expression.
    used: String,
    /// Where tflint finds a ruleset's plugin, and its config block.
    plugin: Plugin,
}

/// Where tflint finds a ruleset's plugin, and its config block (`{name}`, `{provider}`, `{version}`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Plugin {
    /// The directory below `TFLINT_PLUGIN_DIR`.
    dir: String,
    /// The config block enabling it.
    block: String,
}

/// A ruleset in use: its tool id, provider and version.
struct Ruleset<'a> {
    name: String,
    provider: &'a str,
    version: String,
}

impl Ruleset<'_> {
    /// `template` with `{name}`, `{provider}` and `{version}` filled in.
    fn fill(&self, template: &str) -> String {
        forge_core::template::fill(
            template,
            &[("name", &self.name), ("provider", self.provider), ("version", &self.version)],
        )
    }
}

fn check(call: &Call<'_>) -> Answer {
    // the rule's scope gives only Terraform files
    let dirs: BTreeSet<&str> = call.files().iter().map(|f| dir_of(f)).collect();
    if dirs.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let data: TflintData = call.data(DATA)?;
    let locks = lock_texts(call, &dirs)?;
    let work = call.req.tmp.join("tflint");
    let plugins = work.join("plugins");
    create_dir(&plugins)?;
    // tflint looks for an installed ruleset's plugin under the config's plugin_dir
    let mut hcl = format!("config {{\n  plugin_dir = {:?}\n}}\n{}", plugins.display().to_string(), data.config);
    for ruleset in used(call, &data, &locks)? {
        let dir = plugins.join(ruleset.fill(&data.plugin.dir));
        create_dir(&dir)?;
        let program = &call.req.tool(&ruleset.name)?.program;
        let link = dir.join(&ruleset.name);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(program, &link);
        #[cfg(not(unix))]
        let linked = std::fs::copy(program, &link).map(drop);
        linked.map_err(|source| ExtError::Write { path: link, source })?;
        hcl.push_str(&ruleset.fill(&data.plugin.block));
    }
    let config = work.join("tflint.hcl");
    std::fs::write(&config, hcl).map_err(|source| ExtError::Write { path: config.clone(), source })?;
    let mut found = Vec::new();
    for d in dirs {
        // `lint`: --chdir {1} --config {2}; tflint prints paths relative to the directory it lints
        let lint = ToolCall::new(TFLINT, "lint")
            .args([".".to_owned(), config.display().to_string()])
            .dir(RunDir::Unit(d.to_owned()));
        for f in call.read_tool(&lint)? {
            found.push(match f.file {
                Some(file) => call.at_line(&file, f.line.unwrap_or(0), f.message),
                None => candidate(Location::Nowhere(Nowhere::Nowhere), f.message, call.severity()),
            });
        }
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The text of the lock file of each directory, or of its nearest ancestor holding one.
fn lock_texts(call: &Call<'_>, dirs: &BTreeSet<&str>) -> Result<Vec<String>, ExtError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in dirs {
        for at in ancestors(d) {
            let lock = join(at, LOCK);
            if !seen.insert(lock.clone()) {
                break;
            }
            if let Some(text) = call.read(&lock)? {
                out.push(text);
                break;
            }
        }
    }
    Ok(out)
}

/// The rulesets a lock file lists the provider of, with their pinned versions.
fn used<'d>(call: &Call<'_>, data: &'d TflintData, locks: &[String]) -> Result<Vec<Ruleset<'d>>, ExtError> {
    let mut out = Vec::new();
    for (provider, name) in &data.rulesets {
        let source = forge_core::template::fill(&data.used, &[("provider", provider)]);
        let used = Regex::new(&source).map_err(|e| ExtError::Unusable {
            what: format!("the data tflint's used {source:?}"),
            why: e.to_string(),
        })?;
        if !locks.iter().any(|t| used.is_match(t)) {
            continue;
        }
        let version = call.req.tool(name)?.version.clone().ok_or_else(|| ExtError::Unusable {
            what: format!("the tool {name}"),
            why: "its tool file has no versions, so Forge does not know which release it is".to_owned(),
        })?;
        out.push(Ruleset { name: name.clone(), provider, version });
    }
    Ok(out)
}

/// Creates `dir` and its parents.
fn create_dir(dir: &Path) -> Result<(), ExtError> {
    std::fs::create_dir_all(dir).map_err(|source| ExtError::Write { path: PathBuf::from(dir), source })
}

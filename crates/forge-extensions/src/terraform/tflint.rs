//! `tflint`: the pinned tflint in each directory of the run's `.tf` / `.tofu` files, with a config of Forge's own
//! (the data `tflint`: a project's `.tflint.hcl` cannot disable rules), plus each pinned provider ruleset whose
//! provider the directory's `.terraform.lock.hcl` lists. The rulesets are declared tools laid out where tflint
//! looks for an installed plugin (the config's `plugin_dir`; no `tflint --init`, which asks GitHub's API). The
//! tool file's `lint` operation runs it and its reader reads it: every issue counts, whatever its severity; a
//! file tflint cannot parse is reported at its line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::pattern::{Pattern, PatternError, escape};
use forge_core::template::{Hole, Template, one_of};
use forge_sdk::action::{ActionResponse, Attribution};
use forge_sdk::tools::{RunDir, ToolCall};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{ancestors, dir_of, join};
use crate::support::{Answer, Call, ExtError};

/// The data the code reads.
pub(crate) const DATA: &str = "tflint";

/// The tool.
const TFLINT: &str = "tflint";

/// The lock file Terraform and OpenTofu write in a module's directory.
const LOCK: &str = ".terraform.lock.hcl";

/// `data/tflint.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "Written")]
#[schemars(with = "Written")]
pub(crate) struct TflintData {
    config: String,
    rulesets: Vec<Pinned>,
    plugin: Plugin,
}

/// The data as written.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "TflintData")]
struct Written {
    /// Forge's own config, before the provider rulesets.
    config: String,
    /// The provider rulesets Forge pins: by the provider a lock file names (`hashicorp/<provider>`), the declared
    /// tool that is its ruleset.
    rulesets: BTreeMap<String, String>,
    /// A lock file's line naming the provider (`{provider}`), as a regular expression.
    used: Template<UsedHole>,
    /// Where tflint finds a ruleset's plugin, and its config block.
    plugin: Plugin,
}

/// A provider's pinned ruleset.
#[derive(Debug, Clone)]
struct Pinned {
    provider: String,
    /// The declared tool that is its ruleset.
    tool: String,
    /// A lock file's line naming the provider.
    used: Pattern,
}

impl TryFrom<Written> for TflintData {
    type Error = PatternError;

    #[expect(clippy::disallowed_methods, reason = "the expression holds a provider's name, read from the project")]
    fn try_from(w: Written) -> Result<TflintData, PatternError> {
        let pinned = |(provider, tool): (String, String)| {
            let used = Pattern::new(&w.used.fill(|UsedHole::Provider| escape(&provider).into()))?;
            Ok(Pinned { provider, tool, used })
        };
        let rulesets = w.rulesets.into_iter().map(pinned).collect::<Result<_, PatternError>>()?;
        Ok(TflintData { config: w.config, rulesets, plugin: w.plugin })
    }
}

/// Where tflint finds a ruleset's plugin, and its config block (`{name}`, `{provider}`, `{version}`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Plugin {
    /// The directory below `TFLINT_PLUGIN_DIR`.
    dir: Template<PluginHole>,
    /// The config block enabling it.
    block: Template<PluginHole>,
}

/// What `used` holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum UsedHole {
    Provider,
}

impl Hole for UsedHole {
    fn parse(name: &str) -> Result<UsedHole, String> {
        one_of(name)
    }
}

/// What a plugin's directory and config block hold.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum PluginHole {
    Name,
    Provider,
    Version,
}

impl Hole for PluginHole {
    fn parse(name: &str) -> Result<PluginHole, String> {
        one_of(name)
    }
}

/// A ruleset in use: its tool id, provider and version.
struct Ruleset<'a> {
    name: &'a str,
    provider: &'a str,
    version: String,
}

impl Ruleset<'_> {
    fn fill(&self, template: &Template<PluginHole>) -> String {
        template.fill(|hole| match hole {
            PluginHole::Name => self.name.into(),
            PluginHole::Provider => self.provider.into(),
            PluginHole::Version => self.version.as_str().into(),
        })
    }
}

pub(crate) fn check(call: &Call<'_>) -> Answer {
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
        let program = &call.req.tool(ruleset.name)?.program;
        let link = dir.join(ruleset.name);
        forge_core::fs::symlink(&link, program).map_err(|source| ExtError::Write { path: link, source })?;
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
        found.extend(call.read_tool(&lint)?.into_iter().map(|f| call.tool_finding(f)));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The text of the lock file of each directory, or of its nearest ancestor holding one.
fn lock_texts(call: &Call<'_>, dirs: &BTreeSet<&str>) -> Result<Vec<String>, ExtError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in dirs {
        for at in ancestors(d) {
            let Some(lock) = join(at, LOCK) else { break };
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
    for Pinned { provider, tool: name, used } in &data.rulesets {
        if !locks.iter().any(|t| used.is_match(t)) {
            continue;
        }
        let version = call.req.tool(name)?.version.clone().ok_or_else(|| ExtError::Unusable {
            what: format!("the tool {name}"),
            why: "its tool file has no versions, so Forge does not know which release it is".to_owned(),
        })?;
        out.push(Ruleset { name, provider, version });
    }
    Ok(out)
}

/// Creates `dir` and its parents.
fn create_dir(dir: &Path) -> Result<(), ExtError> {
    std::fs::create_dir_all(dir).map_err(|source| ExtError::Write { path: PathBuf::from(dir), source })
}

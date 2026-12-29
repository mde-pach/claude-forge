//! `tflint`: the pinned tflint in each directory of the run's `.tf` / `.tofu` files, with the project's
//! config, the nearest one above it, whose plugins are the project's to install; without one, with a config of Forge's own
//! (the data `tflint`), plus each pinned provider ruleset whose provider the directory's `.terraform.lock.hcl` lists. The rulesets are declared tools laid out where tflint
//! looks for an installed plugin (the config's `plugin_dir`; no `tflint --init`, which asks GitHub's API). The
//! tool file's `lint` operation runs it and says its findings: every issue counts, whatever its severity; a
//! file tflint cannot parse is reported at its line.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::holes;
use forge_core::pattern::{Pattern, PatternError, escape};
use forge_core::template::Template;
use forge_sdk::action::{ActionResponse, Attribution};
use forge_sdk::tools::{RunDir, ToolCall};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{dir_of, upward};
use crate::support::{Answer, Call, ExtError, create_dir};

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

holes! {
    /// What `used` holds.
    UsedHole {
        Provider,
    }

    /// What a plugin's directory and config block hold.
    PluginHole {
        Name,
        Provider,
        Version,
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
    let names: Vec<&str> = call.req.config(TFLINT)?.iter().map(|place| place.file.as_str()).collect();
    let project = |dir: &str| upward(dir, &names).map(|(_, _, file)| file).find(|file| call.unit().is_file(file));
    let (theirs, ours): (Vec<_>, Vec<_>) =
        dirs.iter().map(|dir| (*dir, project(dir))).partition(|(_, own)| own.is_some());
    let mut runs: Vec<(&str, String)> = Vec::new();
    for (dir, own) in theirs {
        runs.extend(own.map(|file| (dir, call.req.unit_dir().join(file).display().to_string())));
    }
    if !ours.is_empty() {
        let ours: BTreeSet<&str> = ours.into_iter().map(|(dir, _)| dir).collect();
        let config = forges(call, &ours)?;
        runs.extend(ours.into_iter().map(|dir| (dir, config.clone())));
    }
    let mut found = Vec::new();
    for (dir, config) in runs {
        // `lint`: --chdir {1} --config {2}; tflint prints paths relative to the directory it lints
        let lint = ToolCall::new(TFLINT, "lint").args([".".to_owned(), config]).dir(RunDir::Unit(dir.to_owned()));
        found.extend(call.read_tool(&lint)?.into_iter().map(|f| call.tool_finding(f)));
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The config file of Forge's own for `dirs`: the data's, and the rulesets of the providers their lock files list.
fn forges(call: &Call<'_>, dirs: &BTreeSet<&str>) -> Result<String, ExtError> {
    let data: TflintData = call.data(DATA)?;
    let locks = lock_texts(call, dirs)?;
    let plugins = call.req.tmp.join("tflint/plugins");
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
    Ok(call.write_tmp("tflint/tflint.hcl", hcl)?.display().to_string())
}

/// The text of the lock file of each directory, or of its nearest ancestor holding one.
fn lock_texts(call: &Call<'_>, dirs: &BTreeSet<&str>) -> Result<Vec<String>, ExtError> {
    let mut read: BTreeMap<String, Option<String>> = BTreeMap::new();
    for dir in dirs {
        for (_, _, lock) in upward(dir, &[LOCK]) {
            let text = match read.entry(lock) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    let text = call.read(new.key())?;
                    new.insert(text)
                }
            };
            if text.is_some() {
                break;
            }
        }
    }
    Ok(read.into_values().flatten().collect())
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

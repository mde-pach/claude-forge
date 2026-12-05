//! `tflint`: the pinned tflint in each directory of the run's `.tf` / `.tofu` files, with a config of Forge's own
//! (the data `tflint`: a project's `.tflint.hcl` cannot disable rules), plus each pinned provider ruleset whose
//! provider the directory's `.terraform.lock.hcl` lists. The rulesets are declared tools laid out where tflint
//! looks for an installed plugin (no `tflint --init`, which asks GitHub's API). Every issue counts, whatever its
//! severity; a file tflint cannot parse is reported at its line.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_sdk::action::{ActionResponse, Attribution, Candidate};
use forge_sdk::{Registry, kind};
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{dir_of, join};
use crate::support::tools::{self, Ran};
use crate::support::{Answer, Call, ExtError, regex, respond};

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
    /// The provider rulesets Forge pins, by the provider a lock file names (`hashicorp/<provider>`); each is the
    /// declared tool `tflint-ruleset-<provider>`.
    rulesets: Vec<String>,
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
        template.replace("{name}", &self.name).replace("{provider}", self.provider).replace("{version}", &self.version)
    }
}

fn check(call: &Call<'_>) -> Answer {
    let dirs: BTreeSet<&str> =
        call.files().iter().filter(|f| f.ends_with(".tf") || f.ends_with(".tofu")).map(|f| dir_of(f)).collect();
    if dirs.is_empty() {
        return Ok(ActionResponse::ran(Vec::new(), Attribution::ByFile));
    }
    let data: TflintData = call.data(DATA)?;
    let tflint = tools::invocation(call.req, TFLINT)?;
    let locks = lock_texts(call, &dirs)?;
    let work = call.req.tmp.join("tflint");
    let plugins = work.join("plugins");
    let mut hcl = data.config.clone();
    for ruleset in used(call, &data, &locks)? {
        let dir = plugins.join(ruleset.fill(&data.plugin.dir));
        create_dir(&dir)?;
        let program = &call.req.tool(&ruleset.name)?.program;
        let link = dir.join(&ruleset.name);
        std::os::unix::fs::symlink(program, &link).map_err(|source| ExtError::Write { path: link, source })?;
        hcl.push_str(&ruleset.fill(&data.plugin.block));
    }
    create_dir(&plugins)?;
    let config = work.join("tflint.hcl");
    std::fs::write(&config, hcl).map_err(|source| ExtError::Write { path: config.clone(), source })?;
    let mut found = Vec::new();
    for d in dirs {
        let chdir = if d.is_empty() { "." } else { d };
        // rulesets are plugin processes reached through a Unix socket under TMPDIR, whose path macOS caps at 104
        // bytes
        let inv = tflint
            .clone()
            .args(["--format", "compact", "--force", "--chdir", chdir, "--config"])
            .arg(&config)
            .cwd(call.unit().root())
            .env("TMPDIR", "/tmp")
            .env("TFLINT_PLUGIN_DIR", &plugins);
        let ran = tools::run(call.ports, TFLINT, &inv)?;
        found.extend(read(call, d, &ran)?);
    }
    Ok(ActionResponse::ran(found, Attribution::ByFile))
}

/// The text of the lock file of each directory, or of its nearest ancestor holding one.
fn lock_texts(call: &Call<'_>, dirs: &BTreeSet<&str>) -> Result<Vec<String>, ExtError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for d in dirs {
        let mut at = *d;
        loop {
            let lock = join(at, LOCK);
            if !seen.insert(lock.clone()) {
                break;
            }
            if let Some(text) = call.read(&lock)? {
                out.push(text);
                break;
            }
            if at.is_empty() {
                break;
            }
            at = dir_of(at);
        }
    }
    Ok(out)
}

/// The rulesets a lock file lists the provider of, with their pinned versions.
fn used<'d>(call: &Call<'_>, data: &'d TflintData, locks: &[String]) -> Result<Vec<Ruleset<'d>>, ExtError> {
    let mut out = Vec::new();
    for provider in &data.rulesets {
        let source = data.used.replace("{provider}", provider);
        let used = Regex::new(&source)
            .map_err(|e| ExtError::Unusable { what: format!("the data tflint's used {source:?}"), why: e.to_string() })?;
        if !locks.iter().any(|t| used.is_match(t)) {
            continue;
        }
        let name = format!("tflint-ruleset-{provider}");
        let version = call.req.tool(&name)?.version.clone();
        out.push(Ruleset { name, provider, version });
    }
    Ok(out)
}

/// The candidates of one directory's run: `path:line:col: Level - message` issues, `error - message` parse
/// errors; an exit 1 with neither could not lint.
fn read(call: &Call<'_>, dir: &str, ran: &Ran) -> Result<Vec<Candidate>, ExtError> {
    let mut out = Vec::new();
    for l in ran.both().lines() {
        let (path, line, message) = if let Some(c) =
            regex!(r"^([^\s:]+):([0-9]+):[0-9]+: (?:Error|Warning|Notice) - (.*)$").captures(l)
        {
            (c[1].to_owned(), c[2].parse().unwrap_or(0), c[3].to_owned())
        } else if let Some(c) = regex!(r"^([^\s:]+):([0-9]+):[0-9]+: error - (.*)$").captures(l) {
            (c[1].to_owned(), c[2].parse().unwrap_or(0), format!("does not parse: {}", &c[3]))
        } else {
            continue;
        };
        out.push(call.at_line(&located(call, dir, &path), line, message));
    }
    if out.is_empty() && !ran.exited_with(&[0]) {
        return Err(ran.failed());
    }
    Ok(out)
}

/// A path tflint printed, unit-relative: tflint prints them relative to `--chdir`.
fn located(call: &Call<'_>, dir: &str, path: &str) -> String {
    let under = join(dir, path);
    if call.unit().is_file(&under) || !call.unit().is_file(path) { under } else { path.to_owned() }
}

/// Creates `dir` and its parents.
fn create_dir(dir: &Path) -> Result<(), ExtError> {
    std::fs::create_dir_all(dir).map_err(|source| ExtError::Write { path: PathBuf::from(dir), source })
}

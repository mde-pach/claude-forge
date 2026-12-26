//! Building a level's desired state from its plan, its decisions and this machine's facts (spec 10 "Desired
//! state"). What needs another layer's knowledge comes in as values or ports ([`Inputs`]): the tool specs
//! (forge-tools), the servers' rendered entries (forge-services), the capability triggers' events, this machine's
//! sandbox values, the person's enabled plugins and the git hooks directory.

pub mod commit;
pub mod formatters;
mod meta;
pub mod norms;
pub(crate) mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::ids::{RuleId, ToolId};
use forge_model::{Audience as Binds, Plan};
use forge_packs::CodeRef;
use forge_packs::model::Depth;
use forge_packs::model::code::kind;
use forge_packs::model::guard;
use forge_packs::model::items::{Level, Os, SandboxValue};
use forge_packs::model::norms_file;
use forge_packs::model::permission::Decision;
use forge_tools::ToolSpecs;
use forge_tools::config::RenderError;
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, Desired, Entry, EntryForm, FileMode, OwnedFile};
use crate::place::{ArtifactPath, Bases, PathError, SettingsFile};
pub use commit::HooksDir;
use forge_core::keypath::Segments;
pub use formatters::{ActiveFormatter, formatters};

/// The Claude Code version this Forge needs (the record's `claude_code_min`), as written.
const CLAUDE_CODE_MIN_TEXT: &str = "2.1.295";

/// The Claude Code version this Forge needs, parsed once (12.6).
pub static CLAUDE_CODE_MIN: std::sync::LazyLock<forge_core::version::Version> = std::sync::LazyLock::new(|| {
    forge_core::version::Version::parse(CLAUDE_CODE_MIN_TEXT)
        .expect("CLAUDE_CODE_MIN_TEXT is a semver version: every apply writes it in the record")
});

/// Where a project's shared settings entries go (10.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTarget {
    /// `.claude/settings.json`, shared.
    Shared,
    /// `.claude/settings.local.json`, this machine's (`--settings-local`).
    Local,
}

/// A server of an active tool, as forge-services renders its `mcp` section for this project (10.32–10.36).
#[derive(Debug, Clone, PartialEq)]
pub struct Server {
    /// The tool serving it.
    pub tool: ToolId,
    /// Its name.
    pub name: String,
    /// Its `.mcp.json` value (`mcpServers.<server>`).
    pub entry: Value,
    /// Its project files, repository-relative, with their content.
    pub files: Vec<(String, String)>,
    /// Its runtime directories, repository-relative.
    pub runtime: Vec<String>,
    /// The Claude Code plugins it conflicts with (by plugin name, before `@`).
    pub conflicts: Vec<String>,
}

/// A `sandbox-value` pack extension's answer, run by the caller through forge-sdk (04.117).
pub trait SandboxValues {
    /// The value `code` finds on this machine: its paths, or `Err` with why there is none (the entry is left out,
    /// with a warning).
    fn find(&self, code: &CodeRef<kind::SandboxValue>) -> Result<Vec<String>, String>;
}

/// What a desired state is built from besides the plan.
pub struct Inputs<'a> {
    /// The tool specs (forge-tools).
    pub tools: &'a ToolSpecs,
    /// The release each tool resolves to here (06.54: codes are written under its names).
    pub versions: &'a BTreeMap<ToolId, forge_core::version::Version>,
    /// `--settings-local`.
    pub settings: SettingsTarget,
    /// The active tools' servers.
    pub servers: &'a [Server],
    /// The hook entries of the level: `(event, matcher group)`, the host's (spec 09 Formats, "Hook entries").
    pub hooks: &'a [(String, Value)],
    /// This machine's OS, when policies name it.
    pub os: Option<Os>,
    /// This machine's sandbox values.
    pub sandbox: &'a dyn SandboxValues,
    /// The plugins the person's user settings enable (their ids, `<name>@<marketplace>`).
    pub user_plugins: &'a BTreeSet<String>,
    /// The person's home directory, for the user level's permission path (10.21).
    pub home: Option<&'a Path>,
    /// The reviewer's definition with this machine's settings (10.37).
    pub reviewer: &'a str,
    /// Where git runs hooks (project level).
    pub hooks_dir: HooksDir,
}

/// A desired state that cannot be built.
#[derive(Debug, thiserror::Error)]
pub enum DesiredError {
    /// A tool config forge-tools cannot render.
    #[error(transparent)]
    Render(#[from] RenderError),
    /// A path a pack or the plan names.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The include setup of a tool has no id (its tool file is not a pack's).
    #[error("{0} is a project tool; its include setup needs a pack")]
    NoPack(ToolId),
}

/// The files whose edits a project always asks about (10.21): Forge's inputs and outputs are edited only with the
/// person's yes.
fn project_asks() -> Vec<String> {
    let norms = format!("{}/{}", norms_file::RULES_DIR, norms_file::ALL);
    ["forge.yaml", "forge.lock", ".forge/**", &norms].iter().map(|f| format!("Edit({f})")).collect()
}

/// The reviewer definition's path under Claude Code's configuration directory.
pub const REVIEWER_FILE: &str = "agents/quality-reviewer.md";

struct Builder<'a, 'p, 'f, 'c> {
    plan: &'p Plan<'f, 'c>,
    bases: &'a Bases,
    inputs: &'a Inputs<'a>,
    built: Built,
}

/// A sandbox entry of a policy in effect, with its value on this machine.
struct SandboxHere<'p> {
    policy: &'p RuleId,
    /// How deep its pack is.
    depth: Depth,
    key: Segments,
    value: Value,
}

/// A desired state and what building it found to say.
#[derive(Debug, Clone)]
pub struct Built {
    /// The desired state.
    pub desired: Desired,
    /// Warnings for the person (a sandbox value this machine lacks).
    pub warnings: Vec<String>,
}

impl Built {
    fn empty(level: Level) -> Built {
        Built { desired: Desired::empty(level), warnings: Vec::new() }
    }
}

/// The desired state of the plan's level.
pub fn build(plan: &Plan<'_, '_>, actual: &Actual, inputs: &Inputs<'_>) -> Result<Built, DesiredError> {
    let bases = actual.bases();
    let mut b = Builder { plan, bases, inputs, built: Built::empty(plan.level()) };
    b.built.desired.meta = Some(meta::meta(plan, inputs.tools));
    b.reviewer()?;
    b.permissions();
    b.policies();
    b.hook_entries();
    if plan.level() == Level::Project {
        for (path, content) in norms::files(plan) {
            b.owned(ArtifactPath::base(&path)?, content, Audience::Shared);
        }
        b.capabilities();
        b.servers()?;
        let specs = inputs.tools.iter().map(AsRef::as_ref);
        tools::artifacts(plan, &|_| true, (specs, inputs.versions), actual, &mut b.built)?;
        commit::artifact(plan.facts().catalog(), actual, &inputs.hooks_dir, &mut b.built.desired);
    }
    Ok(b.built)
}

/// The tool configs of `plan`'s rule `rule` alone (06.59–06.64): Forge's layer of each tool and the include that
/// makes the project's config read it, as [`build`] makes them. `forge pack test` commits them with a case's head
/// (04.84).
pub fn tool_configs(
    plan: &Plan<'_, '_>,
    rule: &RuleId,
    specs: &ToolSpecs,
    actual: &Actual,
) -> Result<Desired, DesiredError> {
    let mut built = Built::empty(plan.level());
    let specs = specs.iter().map(AsRef::as_ref);
    tools::artifacts(plan, &|id| id == rule, (specs, &BTreeMap::new()), actual, &mut built)?;
    Ok(built.desired)
}

impl Builder<'_, '_, '_, '_> {
    fn owned(&mut self, path: ArtifactPath, content: String, audience: Audience) {
        self.built.desired.files.push(OwnedFile {
            path,
            content,
            mode: FileMode::Plain,
            audience,
            consent: Consent::None,
        });
    }

    /// The shared entries' file and audience at this level (10.20, 10.69).
    fn shared_target(&self) -> (ArtifactPath, Audience) {
        match (self.plan.level(), self.inputs.settings) {
            (Level::User, _) => (self.bases.settings(SettingsFile::Settings), Audience::Machine),
            (Level::Project, SettingsTarget::Shared) => (self.bases.settings(SettingsFile::Settings), Audience::Shared),
            (Level::Project, SettingsTarget::Local) => (self.bases.settings(SettingsFile::Local), Audience::Machine),
        }
    }

    /// This machine's entries' file: `settings.local.json` at project level, the user settings at user level.
    fn machine_target(&self) -> (ArtifactPath, Audience) {
        match self.plan.level() {
            Level::User => (self.bases.settings(SettingsFile::Settings), Audience::Machine),
            Level::Project => (self.bases.settings(SettingsFile::Local), Audience::Machine),
        }
    }

    /// The target of an item's entries by whom it binds (10.25): `None` for nobody.
    fn target_of(&self, binds: Binds) -> Option<(ArtifactPath, Audience)> {
        match binds {
            Binds::Everyone => Some(self.shared_target()),
            Binds::ThisPerson => Some(self.machine_target()),
            Binds::Nobody => None,
        }
    }

    fn entry(&mut self, (file, audience): (ArtifactPath, Audience), key: Segments, value: Value) {
        let form = if value.is_array() { EntryForm::Append } else { EntryForm::SetIfAbsent };
        match value {
            Value::Array(items) => {
                for v in items {
                    self.push_entry(Entry { file: file.clone(), key: key.clone(), value: v, form, audience });
                }
            }
            v => self.push_entry(Entry { file, key, value: v, form, audience }),
        }
    }

    fn push_entry(&mut self, e: Entry) {
        if !self.built.desired.entries.contains(&e) {
            self.built.desired.entries.push(e);
        }
    }

    fn reviewer(&mut self) -> Result<(), PathError> {
        let path = self.bases.claude_path(REVIEWER_FILE)?;
        self.owned(path, self.inputs.reviewer.to_owned(), Audience::Machine);
        Ok(())
    }

    fn permissions(&mut self) {
        let target = self.shared_target();
        let asks: Vec<String> = match self.plan.level() {
            Level::Project => project_asks(),
            Level::User => {
                let lock = self.bases.shared_record();
                let shown = self.inputs.home.and_then(|h| forge_core::relpath::tilde(&lock, h));
                let shown = shown.unwrap_or_else(|| format!("/{}", lock.display()));
                vec![format!("Edit({shown})")]
            }
        };
        self.entry(
            target,
            Segments::new(["permissions", "ask"]),
            Value::Array(asks.into_iter().map(Value::String).collect()),
        );
    }

    /// Permission and sandbox policies (10.22, 10.23, 10.25).
    fn policies(&mut self) {
        let mut sandbox: Vec<SandboxHere<'_>> = Vec::new();
        let mut policies: Vec<_> = self.plan.policies().filter(|p| p.is_active()).collect();
        policies.sort_by_key(|p| std::cmp::Reverse(p.policy.provenance.owner.depth()));
        for p in policies {
            let Some(target) = self.target_of(p.binding.audience()) else {
                continue;
            };
            for decision in [Decision::Deny, Decision::Ask] {
                for entry in p.policy.judges.entries(decision) {
                    let guard::Entry::Calls(guard::Calls { rules, settings: true, .. }) = entry else { continue };
                    for rule in rules {
                        let list = Segments::new(["permissions", <&str>::from(decision)]);
                        self.entry(target.clone(), list, one(rule));
                    }
                }
            }
            for s in p.policy.sandbox.iter().filter(|s| s.os.is_none_or(|os| Some(os) == self.inputs.os)) {
                let (policy, key) = (&p.policy.id, Segments::new(["sandbox"]).join(&s.key));
                let value = match &s.value {
                    SandboxValue::Literal(v) => v.clone(),
                    SandboxValue::Found(code) => match self.inputs.sandbox.find(code) {
                        Ok(paths) => Value::Array(paths.into_iter().map(Value::String).collect()),
                        Err(why) => {
                            self.built.warnings.push(format!("{policy}: {key} is left out: {why}"));
                            continue;
                        }
                    },
                };
                sandbox.push(SandboxHere { policy, depth: p.policy.provenance.owner.depth(), key, value });
            }
        }
        while let Some(first) = sandbox.first() {
            let key = first.key.clone();
            let (same, others) = sandbox.into_iter().partition(|s| s.key == key);
            self.sandbox_key(key, same);
            sandbox = others;
        }
    }

    /// What `entries`, every entry of the sandbox key `key`, deepest first, write in this machine's settings: lists
    /// merge, a deeper pack's scalar wins, and of two values of one depth that are neither, none is written
    /// (04.116).
    fn sandbox_key(&mut self, key: Segments, entries: Vec<SandboxHere<'_>>) {
        let mut kept: Vec<Value> = Vec::new();
        for depth in entries.chunk_by(|a, b| a.depth == b.depth) {
            if depth.iter().all(|s| s.value.is_array()) {
                kept.extend(depth.iter().map(|s| s.value.clone()));
                continue;
            }
            if kept.is_empty() {
                if depth.iter().all(|s| s.value == depth[0].value) {
                    kept.push(depth[0].value.clone());
                } else {
                    let policies: Vec<&str> = depth.iter().map(|s| s.policy.as_str()).collect();
                    self.built.warnings.push(format!(
                        "{key} is left out: {}, of packs at the same depth, set it to values that do not combine",
                        forge_core::text::and_list(&policies)
                    ));
                }
            }
            break;
        }
        for value in kept {
            self.entry(self.machine_target(), key.clone(), value);
        }
    }

    fn hook_entries(&mut self) {
        let target = self.shared_target();
        for (event, group) in self.inputs.hooks {
            self.entry(target.clone(), Segments::new(["hooks", event.as_str()]), Value::Array(vec![group.clone()]));
        }
    }

    /// 10.24: with an active capability or catalogue, the command printing one is allowed.
    fn capabilities(&mut self) {
        let capabilities = self.plan.capabilities().filter(|c| c.is_active()).map(|c| c.binding.audience());
        let catalogues = self.plan.catalogues().filter(|c| c.is_active()).map(|c| c.binding.audience());
        let binds: Vec<Binds> = capabilities.chain(catalogues).collect();
        let target = if binds.contains(&Binds::Everyone) {
            self.target_of(Binds::Everyone)
        } else if binds.contains(&Binds::ThisPerson) {
            self.target_of(Binds::ThisPerson)
        } else {
            None
        };
        if let Some(t) = target {
            self.entry(
                t,
                Segments::new(["permissions", "allow"]),
                one(format!("Bash({})", forge_core::use_command("*"))),
            );
        }
    }

    /// 10.32–10.36: each active tool's server.
    fn servers(&mut self) -> Result<(), PathError> {
        let target = self.shared_target();
        for s in self.inputs.servers {
            let name = &s.name;
            if self.inputs.settings == SettingsTarget::Shared {
                let mcp = (self.bases.settings(SettingsFile::Mcp), Audience::Shared);
                self.entry(mcp, Segments::new(["mcpServers", name.as_str()]), s.entry.clone());
            }
            self.entry(target.clone(), Segments::new(["enabledMcpjsonServers"]), one(name));
            self.entry(target.clone(), Segments::new(["permissions", "allow"]), one(format!("mcp__{name}")));
            for (path, content) in &s.files {
                self.owned(ArtifactPath::base(path)?, content.clone(), Audience::Shared);
            }
            for dir in &s.runtime {
                self.built.desired.runtime.push(ArtifactPath::base(dir)?);
            }
            let conflicts = |plugin: &&String| s.conflicts.iter().any(|c| Some(c.as_str()) == plugin.split('@').next());
            for plugin in self.inputs.user_plugins.iter().filter(conflicts) {
                let local = (self.bases.settings(SettingsFile::Local), Audience::Machine);
                self.entry(local, Segments::new(["enabledPlugins", plugin.as_str()]), Value::Bool(false));
            }
        }
        Ok(())
    }
}

/// A list of one string, the value of an appended entry.
fn one(item: impl ToString) -> Value {
    Value::Array(vec![Value::String(item.to_string())])
}

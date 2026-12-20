//! Building a level's desired state from its plan, its decisions and this machine's facts (spec 10 "Desired
//! state"). What needs another layer's knowledge comes in as values or ports ([`Inputs`]): the tool specs
//! (forge-tools), the servers' rendered facets (forge-services), the capability triggers' events, this machine's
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
use forge_packs::model::code::kind;
use forge_packs::model::items::{Decision, Level, Os, PolicyBody, SandboxEntry, SandboxValue, Via};
use forge_tools::ToolSpecs;
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, Desired, Entry, EntryForm, FileMode, OwnedFile, Runtime};
use crate::place::{ArtifactPath, Bases, PathError, SettingsFile};
pub use commit::HooksDir;
use forge_core::keypath::Segments;
pub use formatters::{ActiveFormatter, formatters};
pub use tools::ToolConfigError;

/// The Claude Code version this Forge needs (the record's `claude_code_min`), as written.
const CLAUDE_CODE_MIN_TEXT: &str = "2.1.295";

/// The Claude Code version this Forge needs, parsed once (12.6).
pub static CLAUDE_CODE_MIN: std::sync::LazyLock<forge_core::version::Version> = std::sync::LazyLock::new(|| {
    forge_core::version::Version::parse(CLAUDE_CODE_MIN_TEXT)
        .expect("CLAUDE_CODE_MIN_TEXT is a semver version: a typo here is caught by its unit test")
});

#[cfg(test)]
mod tests {
    #[test]
    fn claude_code_min_is_a_version() {
        assert_eq!(super::CLAUDE_CODE_MIN.to_string(), super::CLAUDE_CODE_MIN_TEXT);
    }
}

/// Where a project's shared settings entries go (10.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTarget {
    /// `.claude/settings.json`, shared.
    Shared,
    /// `.claude/settings.local.json`, this machine's (`--settings-local`).
    Local,
}

/// A server's tools by kind, from its tool's `serve.mcp.tools` (09.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerTools {
    /// The server name.
    pub server: String,
    /// Its read tools.
    pub read: Vec<String>,
    /// Its edit tools.
    pub edit: Vec<String>,
}

/// A server of an active tool, as forge-services renders its `serve.mcp` facet for this project (10.32–10.36).
#[derive(Debug, Clone, PartialEq)]
pub struct Server {
    /// The tool serving it.
    pub tool: ToolId,
    /// Its tools by kind (its name is `tools.server`).
    pub tools: ServerTools,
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
    /// This machine's OS.
    pub os: Os,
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
    /// A tool config.
    #[error(transparent)]
    ToolConfig(#[from] ToolConfigError),
    /// A path a pack or the plan names.
    #[error(transparent)]
    Path(#[from] PathError),
}

/// Project-level asks always written (10.21): Forge's inputs and outputs are edited only with the person's yes.
const PROJECT_ASKS: &[&str] =
    &["Edit(forge.yaml)", "Edit(forge.lock)", "Edit(.forge/**)", "Edit(.claude/rules/forge-*.md)"];

/// The permission a capability's on-demand command needs (10.24).
const USE_ALLOW: &str = "Bash(claude-forge use *)";

/// The reviewer definition's path under Claude Code's configuration directory.
pub const REVIEWER_FILE: &str = "agents/quality-reviewer.md";

struct Builder<'a, 'p, 'f, 'c> {
    plan: &'p Plan<'f, 'c>,
    bases: &'a Bases,
    inputs: &'a Inputs<'a>,
    out: Desired,
    warnings: Vec<String>,
}

/// A desired state and what building it found to say.
#[derive(Debug, Clone)]
pub struct Built {
    /// The desired state.
    pub desired: Desired,
    /// Warnings for the person (a sandbox value this machine lacks).
    pub warnings: Vec<String>,
}

/// The desired state of the plan's level.
pub fn build(plan: &Plan<'_, '_>, actual: &Actual, inputs: &Inputs<'_>) -> Result<Built, DesiredError> {
    let bases = actual.bases();
    let mut b = Builder { plan, bases, inputs, out: Desired::empty(plan.level()), warnings: Vec::new() };
    b.out.meta = Some(meta::meta(plan, inputs.tools));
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
        let t = tools::artifacts(plan, &|_| true, inputs.tools.iter().map(AsRef::as_ref), inputs.versions, actual)?;
        b.out.files.extend(t.files);
        b.out.includes.extend(t.includes);
        b.warnings.extend(t.warnings);
        match commit::artifact(plan.facts().catalog(), actual, &inputs.hooks_dir) {
            Some(commit::CommitArtifact::Hook(f)) => b.out.files.push(f),
            Some(commit::CommitArtifact::Block(block)) => b.out.blocks.push(block),
            None => {}
        }
    }
    let Builder { out, warnings, .. } = b;
    Ok(Built { desired: out, warnings })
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
    let t = tools::artifacts(plan, &|id| id == rule, specs.iter().map(AsRef::as_ref), &BTreeMap::new(), actual)?;
    Ok(Desired { files: t.files, includes: t.includes, ..Desired::empty(plan.level()) })
}

impl Builder<'_, '_, '_, '_> {
    fn owned(&mut self, path: ArtifactPath, content: String, audience: Audience) {
        self.out.files.push(OwnedFile { path, content, mode: FileMode::Plain, audience, consent: Consent::None });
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
        if !self.out.entries.contains(&e) {
            self.out.entries.push(e);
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
            Level::Project => PROJECT_ASKS.iter().map(|a| (*a).to_owned()).collect(),
            Level::User => {
                let lock = self.bases.shared_record();
                let shown = match self.inputs.home.and_then(|h| lock.strip_prefix(h).ok()) {
                    Some(rel) => format!("~/{}", rel.display()),
                    None => format!("/{}", lock.display()),
                };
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
        // Resolution 93: of two sandbox entries setting one scalar key, the deeper pack's wins; written deepest
        // first, the first scalar written stays (`SetIfAbsent`).
        let mut policies: Vec<_> = self.plan.policies().filter(|p| p.placement.at().is_some()).collect();
        policies.sort_by_key(|p| std::cmp::Reverse(p.policy.provenance.owner.depth()));
        for p in policies {
            let PolicyBody::Controls { permissions, sandbox, .. } = &p.policy.body else {
                continue;
            };
            let Some(target) = self.target_of(p.binding.audience()) else {
                continue;
            };
            for perm in permissions.iter().filter(|x| x.via == Via::Settings) {
                let list = match perm.decision {
                    Decision::Deny => "deny",
                    Decision::Ask => "ask",
                };
                self.entry(target.clone(), Segments::new(["permissions", list]), one(&perm.rule));
            }
            for s in sandbox.iter().filter(|s| s.os.is_none_or(|os| os == self.inputs.os)) {
                self.sandbox_entry(&p.policy.id, s);
            }
        }
    }

    /// A sandbox entry of `policy`, in this machine's settings, unless a deeper pack's policy set the scalar key.
    fn sandbox_entry(&mut self, policy: &RuleId, s: &SandboxEntry) {
        let key = Segments::new(["sandbox"]).join(&s.key);
        let value = match &s.value {
            SandboxValue::Literal(v) => v.clone(),
            SandboxValue::Found(code) => match self.inputs.sandbox.find(code) {
                Ok(paths) => Value::Array(paths.into_iter().map(Value::String).collect()),
                Err(why) => return self.warnings.push(format!("{policy}: {key} is left out: {why}")),
            },
        };
        let machine = self.machine_target();
        if value.is_array() || !self.out.entries.iter().any(|e| e.file == machine.0 && e.key == key) {
            self.entry(machine, key, value);
        }
    }

    fn hook_entries(&mut self) {
        let target = self.shared_target();
        for (event, group) in self.inputs.hooks {
            self.entry(target.clone(), Segments::new(["hooks", event.as_str()]), Value::Array(vec![group.clone()]));
        }
    }

    /// 10.24: with an active capability, the command printing one is allowed.
    fn capabilities(&mut self) {
        let binds: Vec<Binds> =
            self.plan.capabilities().filter(|c| c.placement.at().is_some()).map(|c| c.binding.audience()).collect();
        let target = if binds.contains(&Binds::Everyone) {
            self.target_of(Binds::Everyone)
        } else if binds.contains(&Binds::ThisPerson) {
            self.target_of(Binds::ThisPerson)
        } else {
            None
        };
        if let Some(t) = target {
            self.entry(t, Segments::new(["permissions", "allow"]), one(USE_ALLOW));
        }
    }

    /// 10.32–10.36: each active tool's server.
    fn servers(&mut self) -> Result<(), PathError> {
        let target = self.shared_target();
        for s in self.inputs.servers {
            let name = &s.tools.server;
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
                self.out.runtime.push(Runtime { path: ArtifactPath::base(dir)? });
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

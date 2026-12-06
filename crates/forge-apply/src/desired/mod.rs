//! Building a level's desired state from its plan, its decisions and this machine's facts (spec 10 "Desired
//! state"). What needs another layer's knowledge comes in as values or ports ([`Inputs`]): the tool specs
//! (forge-tools), the servers' rendered facets (forge-services), the capability triggers' events, this machine's
//! sandbox values, the person's enabled plugins and the git hooks directory.

pub mod commit;
pub mod formatters;
pub mod hooks;
pub mod norms;
pub(crate) mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::FORGE_VERSION;
use forge_core::hash::Sha256Hex;
use forge_core::ids::ToolId;
use forge_model::{Audience as Binds, Plan};
use forge_packs::CodeRef;
use forge_packs::model::code::kind;
use forge_packs::model::items::{
    Action, Decision, Enforcement, Level, Os, PolicyBody, SandboxValue, ScopeFiles, Via,
};
use forge_packs::model::values::{FilePattern, Polarity};
use forge_tools::ToolSpecs;
use serde_json::Value;

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, Desired, Entry, EntryForm, FileMode, OwnedFile, Runtime};
use crate::place::{ArtifactPath, Bases, KeyPath, PathError, SettingsFile};
use crate::record::Meta;
pub use commit::HooksDir;
pub use formatters::{ActiveFormatter, formatters};
pub use hooks::{ServerTools, TriggerEvent};
pub use tools::ToolConfigError;

/// The Claude Code version this Forge needs (the record's `claude_code_min`).
pub const CLAUDE_CODE_MIN: &str = "2.1.295";

/// Where a project's shared settings entries go (10.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTarget {
    /// `.claude/settings.json`, shared.
    Shared,
    /// `.claude/settings.local.json`, this machine's (`--settings-local`).
    Local,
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

/// The reviewer's settings on this machine (10.37).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewer {
    /// `FORGE_REVIEW_MODEL`, else `inherit`.
    pub model: String,
    /// `FORGE_REVIEW_EFFORT`, else `medium`.
    pub effort: String,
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
    /// The capability triggers' events.
    pub triggers: &'a [TriggerEvent],
    /// This machine's OS.
    pub os: Os,
    /// This machine's sandbox values.
    pub sandbox: &'a dyn SandboxValues,
    /// The plugins the person's user settings enable (their ids, `<name>@<marketplace>`).
    pub user_plugins: &'a BTreeSet<String>,
    /// The person's home directory, for the user level's permission path (10.21).
    pub home: Option<&'a Path>,
    /// The reviewer's settings.
    pub reviewer: Reviewer,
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
const PROJECT_ASKS: &[&str] = &[
    "Edit(forge.yaml)",
    "Edit(forge.lock)",
    "Edit(.forge/**)",
    "Edit(.claude/rules/forge-*.md)",
];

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
pub fn build(
    plan: &Plan<'_, '_>,
    actual: &Actual,
    inputs: &Inputs<'_>,
) -> Result<Built, DesiredError> {
    let bases = actual.bases();
    let mut b = Builder {
        plan,
        bases,
        inputs,
        out: Desired::empty(plan.level()),
        warnings: Vec::new(),
    };
    b.out.meta = Some(b.meta());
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
        let t = tools::artifacts(
            plan,
            inputs.tools.iter().map(AsRef::as_ref),
            inputs.versions,
            actual,
        )?;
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
    Ok(Built {
        desired: out,
        warnings,
    })
}

impl Builder<'_, '_, '_, '_> {
    fn owned(&mut self, path: ArtifactPath, content: String, audience: Audience) {
        self.out.files.push(OwnedFile {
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
            (Level::User, _) => (
                self.bases.settings(SettingsFile::Settings),
                Audience::Machine,
            ),
            (Level::Project, SettingsTarget::Shared) => (
                self.bases.settings(SettingsFile::Settings),
                Audience::Shared,
            ),
            (Level::Project, SettingsTarget::Local) => {
                (self.bases.settings(SettingsFile::Local), Audience::Machine)
            }
        }
    }

    /// This machine's entries' file: `settings.local.json` at project level, the user settings at user level.
    fn machine_target(&self) -> (ArtifactPath, Audience) {
        match self.plan.level() {
            Level::User => (
                self.bases.settings(SettingsFile::Settings),
                Audience::Machine,
            ),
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

    fn entry(&mut self, (file, audience): (ArtifactPath, Audience), key: KeyPath, value: Value) {
        let form = if value.is_array() {
            EntryForm::Append
        } else {
            EntryForm::SetIfAbsent
        };
        match value {
            Value::Array(items) => {
                for v in items {
                    self.push_entry(Entry {
                        file: file.clone(),
                        key: key.clone(),
                        value: v,
                        form,
                        audience,
                    });
                }
            }
            v => self.push_entry(Entry {
                file,
                key,
                value: v,
                form,
                audience,
            }),
        }
    }

    fn push_entry(&mut self, e: Entry) {
        if !self.out.entries.contains(&e) {
            self.out.entries.push(e);
        }
    }

    fn reviewer(&mut self) -> Result<(), PathError> {
        let r = &self.inputs.reviewer;
        let content = format!(
            "---\nname: {}\ndescription: Forge's reviewer. Answers one question Forge asks about a tool call in a session nobody attends.\nmodel: {}\neffort: {}\nbackground: false\n---\nYou review one tool call for Forge. Read the question, look at what you need, and answer with the verdict it asks for (allow or deny) and one short paragraph saying why. Never edit files or run commands.\n",
            hooks::REVIEWER,
            r.model,
            r.effort
        );
        let path = self.bases.claude_path(REVIEWER_FILE)?;
        self.owned(path, content, Audience::Machine);
        Ok(())
    }

    fn permissions(&mut self) {
        let target = self.shared_target();
        match self.plan.level() {
            Level::Project => {
                for ask in PROJECT_ASKS {
                    self.entry(
                        target.clone(),
                        KeyPath::new(["permissions", "ask"]),
                        Value::Array(vec![Value::String((*ask).to_owned())]),
                    );
                }
            }
            Level::User => {
                let lock = self.bases.shared_record();
                let shown = match self.inputs.home.and_then(|h| lock.strip_prefix(h).ok()) {
                    Some(rel) => format!("~/{}", rel.display()),
                    None => format!("/{}", lock.display()),
                };
                self.entry(
                    target,
                    KeyPath::new(["permissions", "ask"]),
                    Value::Array(vec![Value::String(format!("Edit({shown})"))]),
                );
            }
        }
    }

    /// Permission and sandbox policies (10.22, 10.23, 10.25).
    fn policies(&mut self) {
        // Resolution 93: of two sandbox entries setting one scalar key, the deeper pack's wins; written deepest
        // first, the first scalar written stays (`SetIfAbsent`).
        let mut policies: Vec<_> = self.plan.policies().collect();
        policies.sort_by_key(|p| std::cmp::Reverse(p.policy.provenance.owner.depth()));
        for p in policies {
            if p.placement.at().is_none() {
                continue;
            }
            let PolicyBody::Controls {
                permissions,
                sandbox,
                ..
            } = &p.policy.body
            else {
                continue;
            };
            let Some(target) = self.target_of(p.binding.audience()) else {
                continue;
            };
            for perm in permissions.iter().filter(|x| x.via == Via::Settings) {
                let key = match perm.decision {
                    Decision::Deny => KeyPath::new(["permissions", "deny"]),
                    Decision::Ask => KeyPath::new(["permissions", "ask"]),
                };
                self.entry(
                    target.clone(),
                    key,
                    Value::Array(vec![Value::String(perm.rule.clone())]),
                );
            }
            let machine = self.machine_target();
            for s in sandbox
                .iter()
                .filter(|s| s.os.is_none_or(|os| os == self.inputs.os))
            {
                // the pack writes the key under Claude Code's `sandbox` settings dotted
                let key = KeyPath::new(std::iter::once("sandbox").chain(s.key.split('.')));
                let value = match &s.value {
                    SandboxValue::Literal(v) => v.clone(),
                    SandboxValue::Found(code) => match self.inputs.sandbox.find(code) {
                        Ok(paths) => Value::Array(paths.into_iter().map(Value::String).collect()),
                        Err(why) => {
                            self.warnings
                                .push(format!("{}: {key} is left out: {why}", p.policy.id));
                            continue;
                        }
                    },
                };
                if !value.is_array()
                    && self
                        .out
                        .entries
                        .iter()
                        .any(|e| e.file == machine.0 && e.key == key)
                {
                    // A deeper pack's policy set this key already.
                    continue;
                }
                self.entry(machine.clone(), key, value);
            }
        }
    }

    fn hook_entries(&mut self) {
        let target = self.shared_target();
        let servers: Vec<ServerTools> = self
            .inputs
            .servers
            .iter()
            .map(|s| s.tools.clone())
            .collect();
        for (event, group) in hooks::groups(self.plan.level(), &servers, self.inputs.triggers) {
            self.entry(
                target.clone(),
                KeyPath::new(["hooks".to_owned(), event]),
                Value::Array(vec![group]),
            );
        }
    }

    /// 10.24: with an active capability, the command printing one is allowed.
    fn capabilities(&mut self) {
        let binds: Vec<Binds> = self
            .plan
            .capabilities()
            .filter(|c| c.placement.at().is_some())
            .map(|c| c.binding.audience())
            .collect();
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
                KeyPath::new(["permissions", "allow"]),
                Value::Array(vec![Value::String(USE_ALLOW.to_owned())]),
            );
        }
    }

    /// 10.32–10.36: each active tool's server.
    fn servers(&mut self) -> Result<(), PathError> {
        let target = self.shared_target();
        for s in self.inputs.servers {
            let name = &s.tools.server;
            if self.inputs.settings == SettingsTarget::Shared {
                let mcp = self.bases.settings(SettingsFile::Mcp);
                self.push_entry(Entry {
                    file: mcp,
                    key: KeyPath::new(["mcpServers", name.as_str()]),
                    value: s.entry.clone(),
                    form: EntryForm::SetIfAbsent,
                    audience: Audience::Shared,
                });
            }
            self.entry(
                target.clone(),
                KeyPath::new(["enabledMcpjsonServers"]),
                Value::Array(vec![Value::String(name.clone())]),
            );
            self.entry(
                target.clone(),
                KeyPath::new(["permissions", "allow"]),
                Value::Array(vec![Value::String(format!("mcp__{name}"))]),
            );
            for (path, content) in &s.files {
                self.owned(ArtifactPath::base(path)?, content.clone(), Audience::Shared);
            }
            for dir in &s.runtime {
                self.out.runtime.push(Runtime {
                    path: ArtifactPath::base(dir)?,
                });
            }
            for plugin in self.inputs.user_plugins {
                let base = plugin.split('@').next().unwrap_or(plugin);
                if s.conflicts.iter().any(|c| c == base) {
                    self.push_entry(Entry {
                        file: self.bases.settings(SettingsFile::Local),
                        key: KeyPath::new(["enabledPlugins", plugin.as_str()]),
                        value: Value::Bool(false),
                        form: EntryForm::SetIfAbsent,
                        audience: Audience::Machine,
                    });
                }
            }
        }
        Ok(())
    }

    /// The record's version keys and tables (spec 10 "The record"): only what binds everyone, so the shared record is
    /// the same on every machine (10.53).
    fn meta(&self) -> Meta {
        let plan = self.plan;
        let facts = plan.facts();
        let mut rules = BTreeMap::new();
        let mut roles: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut called: BTreeSet<ToolId> = BTreeSet::new();
        for r in plan.rules() {
            if r.placement.at().is_none() || r.binding.audience() != Binds::Everyone {
                continue;
            }
            rules.insert(r.rule.id.to_string(), r.rule.provenance.hash.to_string());
            if let ScopeFiles::Matching(patterns) = &r.rule.scope.files {
                for p in patterns.entries() {
                    if let FilePattern::Role { role, .. } = p {
                        let globs = facts
                            .roles()
                            .get(role)
                            .map(|eff| {
                                eff.patterns()
                                    .iter()
                                    .map(|x| match x.polarity {
                                        Polarity::Include => x.glob.clone(),
                                        Polarity::Exclude => format!("!{}", x.glob),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        roles.insert(role.to_string(), globs);
                    }
                }
            }
            for e in &r.rule.enforce {
                match e {
                    Enforcement::Tool(t) => {
                        called.insert(t.tool.clone());
                    }
                    Enforcement::Run(run) => {
                        for a in std::iter::once(&run.whole)
                            .chain(run.files.iter())
                            .chain(run.format_stdin.iter())
                        {
                            match a {
                                Action::Tool { tool, .. } => {
                                    called.insert(tool.clone());
                                }
                                Action::Shell { tools, .. } => called.extend(tools.iter().cloned()),
                                Action::Function { .. } | Action::Extension { .. } => {}
                            }
                        }
                    }
                    Enforcement::AstGrep(_)
                    | Enforcement::Grep(_)
                    | Enforcement::Keys(_)
                    | Enforcement::Files(_) => {}
                }
            }
        }
        for p in plan.policies() {
            if p.placement.at().is_some() && p.binding.audience() == Binds::Everyone {
                rules.insert(
                    p.policy.id.to_string(),
                    p.policy.provenance.hash.to_string(),
                );
            }
        }
        let capabilities: BTreeMap<String, String> = plan
            .capabilities()
            .filter(|c| c.placement.at().is_some() && c.binding.audience() == Binds::Everyone)
            .map(|c| {
                (
                    c.capability.id.to_string(),
                    c.capability.provenance.hash.to_string(),
                )
            })
            .collect();
        let tools: BTreeMap<String, String> = called
            .iter()
            .filter_map(|t| self.inputs.tools.get(t))
            .filter_map(|s| {
                s.pin
                    .as_ref()
                    .map(|p| (s.id().to_string(), p.release.to_string()))
            })
            .collect();
        let mut fp = String::new();
        for (id, at) in plan.activation().active() {
            fp.push_str(&format!("pack {id} {:?}\n", at.dirs(facts.units())));
        }
        for (id, h) in &rules {
            fp.push_str(&format!("rule {id} {h}\n"));
        }
        for (role, globs) in &roles {
            fp.push_str(&format!("role {role} {}\n", globs.join(" ")));
        }
        Meta {
            forge: FORGE_VERSION.to_owned(),
            claude_code_min: CLAUDE_CODE_MIN.to_owned(),
            plan: Sha256Hex::of_bytes(fp.as_bytes()).to_string(),
            rules,
            capabilities,
            roles,
            tools,
        }
    }
}

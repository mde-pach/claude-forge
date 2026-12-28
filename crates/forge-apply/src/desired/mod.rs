//! Building a level's desired state from its plan, its decisions and this machine's facts (spec 10 "Desired
//! state"). What needs another layer's knowledge comes in as values or ports ([`Inputs`]): the releases
//! tools resolve to (forge-tools), the servers' rendered entries (forge-services), the capability triggers' events, this machine's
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
use forge_packs::model::guard;
use forge_packs::model::items::{Level, SandboxEntry};
use forge_packs::model::norms_file;
use forge_packs::model::permission::Decision;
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

/// What a desired state is built from besides the plan.
pub struct Inputs<'a> {
    /// The release each tool resolves to here (06.54: codes are written under its names).
    pub versions: &'a BTreeMap<ToolId, forge_core::version::Version>,
    /// `--settings-local`.
    pub settings: SettingsTarget,
    /// The active tools' servers.
    pub servers: &'a [Server],
    /// The hook entries of the level: `(event, matcher group)`, the host's (spec 09 Formats, "Hook entries").
    pub hooks: &'a [(String, Value)],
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
    b.built.desired.meta = Some(meta::meta(plan));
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
        tools::artifacts(plan, &|_| true, inputs.versions, actual, &mut b.built)?;
        commit::artifact(plan.facts().catalog(), actual, &inputs.hooks_dir, &mut b.built.desired);
    }
    Ok(b.built)
}

/// The tool configs of `plan`'s rule `rule` alone (06.59–06.64): Forge's layer of each tool and the include that
/// makes the project's config read it, as [`build`] makes them. `forge pack test` commits them with a case's head
/// (04.84).
pub fn tool_configs(plan: &Plan<'_, '_>, rule: &RuleId, actual: &Actual) -> Result<Desired, DesiredError> {
    let mut built = Built::empty(plan.level());
    tools::artifacts(plan, &|id| id == rule, &BTreeMap::new(), actual, &mut built)?;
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
        let mut sandbox: Vec<&SandboxEntry> = Vec::new();
        let mut policies: Vec<_> = self.plan.policies().filter(|p| p.is_active()).collect();
        policies.sort_by_key(|p| std::cmp::Reverse(p.item.provenance.owner.depth()));
        for p in policies {
            let Some(target) = self.target_of(p.binding.audience()) else {
                continue;
            };
            for decision in [Decision::Deny, Decision::Ask] {
                for case in p.item.judges.cases(decision) {
                    let guard::Case::Call { holder, .. } = case else { continue };
                    let guard::Holder::ClaudeCode(rules) = &**holder else { continue };
                    for rule in rules {
                        let list = Segments::new(["permissions", <&str>::from(decision)]);
                        self.entry(target.clone(), list, one(rule));
                    }
                }
            }
            sandbox.extend(&p.item.sandbox);
        }
        self.sandbox(&sandbox);
    }

    /// What `entries`, deepest pack first, write in this machine's settings: of one key lists merge, and else the
    /// deepest pack's value wins (04.116); two of one depth that differ are refused at load.
    fn sandbox(&mut self, entries: &[&SandboxEntry]) {
        for (i, entry) in entries.iter().enumerate() {
            let same = || entries[..i].iter().filter(|e| e.key == entry.key);
            if same().next().is_none() || (entry.value.is_array() && same().all(|e| e.value.is_array())) {
                let key = Segments::new(["sandbox"]).join(&entry.key);
                self.entry(self.machine_target(), key, entry.value.clone());
            }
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

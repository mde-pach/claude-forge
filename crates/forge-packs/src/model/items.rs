//! Packs and the items they hold that the plan decides: rules, policies, capabilities, setups (spec 02, 04, 05).

use std::collections::BTreeMap;
use std::time::Duration;

use forge_core::version::VersionRange;
use serde_json::{Map, Value};

use crate::ids::{ActionId, CapabilityId, DataName, EcosystemId, LanguageId, OpName, PackId, RuleId, SetupId, ToolId};
use crate::model::code::{CodeEntry, CodeRef, kind};
use crate::model::condition::{Condition, Plan, Run};
use crate::model::values::{FilePatterns, Pattern, Template};
use crate::model::{Provenance, Section};
use crate::source::Content;

// ---------------------------------------------------------------------------------------------------------------
// Packs

/// Which plans a pack can be active in (02.17, 02.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// Project-level plans.
    Project,
    /// User-level plans (`~/.claude`).
    User,
}

/// How a pack becomes active.
#[derive(Debug, Clone)]
pub enum Activation {
    /// A user-level pack: active in every user-level plan, never in a project's (02.18).
    User,
    /// A project-level pack: active where its parent is and its own condition holds (02.9–02.11).
    When(Condition<Plan>),
}

impl Activation {
    /// The pack's level.
    pub fn level(&self) -> Level {
        match self {
            Activation::User => Level::User,
            Activation::When(_) => Level::Project,
        }
    }
}

/// Text the agent reads while the pack is active (spec 05).
#[derive(Debug, Clone)]
pub struct Norm {
    /// The text.
    pub text: String,
    /// Where in the pack's units it applies; absent `when`: everywhere the pack is.
    pub when: Condition<Plan>,
}

/// A tool diagnostic a pack switches off where it is active (spec 04).
#[derive(Debug, Clone)]
pub struct ToolOff {
    /// The tool.
    pub tool: ToolId,
    /// The diagnostic, as the tool names it.
    pub code: String,
    /// Why its fix is harmful there.
    pub reason: String,
}

/// A pack's `settings` Shape: the JSON Schema subset of spec 02 that validates its section of `forge.yaml`.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape(Value);

impl Shape {
    pub(crate) fn new(schema: Value) -> Shape {
        Shape(schema)
    }

    /// The shape as a JSON Schema.
    pub fn schema(&self) -> &Value {
        &self.0
    }
}

/// A pack (spec 02).
#[derive(Debug, Clone)]
pub struct Pack {
    /// Its id: its directory path.
    pub id: PackId,
    /// Its `pack.yaml`.
    pub provenance: Provenance,
    /// One line: what it knows.
    pub description: String,
    /// Its level and own condition.
    pub activation: Activation,
    /// Its norms.
    pub norms: Vec<Norm>,
    /// The pack extensions it binds (bundled packs only).
    pub code: Vec<CodeEntry>,
    /// The shape of its `forge.yaml` settings section; `None`: it takes no settings.
    pub settings: Option<Shape>,
    /// Tool diagnostics it switches off.
    pub tool_off: Vec<ToolOff>,
    /// Its parent pack.
    pub parent: Option<PackId>,
    /// Its child packs.
    pub children: Vec<PackId>,
    /// The packs it composes: its parent chain and the packs its own `when` names positively (02.21, 02.44).
    pub composes: Vec<PackId>,
}

// ---------------------------------------------------------------------------------------------------------------
// Rules

/// How bad a rule's finding is (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Blocks the turn until fixed or accepted.
    Error,
    /// Reported at the end of the turn, never blocking.
    Advice,
    /// Reported in the turn, never blocking.
    AdviceInTurn,
}

/// Whether a rule also judges files in the run's scratch directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scratch {
    /// Only the repository's files.
    Repository,
    /// The scratch directory's files too (`scratch: true`).
    Included,
}

/// Which files a rule judges (spec 04 Scope).
#[derive(Debug, Clone)]
pub enum ScopeFiles {
    /// Every file of the language (or every file).
    All,
    /// The files the patterns match.
    Matching(FilePatterns),
}

/// A rule's scope.
#[derive(Debug, Clone)]
pub struct Scope {
    /// The language whose files it judges; `None`: any file.
    pub language: Option<LanguageId>,
    /// Which files.
    pub files: ScopeFiles,
    /// Whether scratch files count.
    pub scratch: Scratch,
}

/// What a pattern enforcement counts (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PatternMode {
    /// Every match in a changed region is a finding.
    Forbid,
    /// The match count in a file must not grow.
    NoIncrease,
    /// The match count in a file must not shrink.
    NoDecrease,
}

/// A type question an `ast-grep` metavariable must answer (`where`).
#[derive(Debug, Clone)]
pub enum TypeTest {
    /// The metavariable's inferred type is one of these.
    Type(Section),
    /// The metavariable's declared type is one of these.
    Declared(Section),
    /// The metavariable resolves to a deprecated symbol.
    Deprecated,
    /// The test does not hold.
    Not(Box<TypeTest>),
}

/// A dependency an enforcement needs installed to judge (`needs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The package.
    pub name: String,
}

/// Whether an enforcement may judge from a stand-in when its real input is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandIn {
    /// Never.
    Refused,
    /// Allowed (`stand_in: true`).
    Allowed,
}

/// An `ast-grep` enforcement: a structural pattern, compiled for the rule's language at load (04.22).
#[derive(Debug, Clone)]
pub struct AstGrep {
    /// What it counts.
    pub mode: PatternMode,
    /// The rule object (`rule`, `constraints`, `utils`), as ast-grep reads it.
    pub rule: Map<String, Value>,
    /// Type tests by metavariable.
    pub where_: Vec<(String, TypeTest)>,
    /// Dependencies it needs.
    pub needs: Vec<Need>,
    /// Stand-in policy.
    pub stand_in: StandIn,
}

/// A `grep` enforcement: line patterns, possibly generated from a data table.
#[derive(Debug, Clone)]
pub struct Grep {
    /// What it counts.
    pub mode: PatternMode,
    /// Each pattern written directly (`pattern`, `patterns[].pattern`), compiled.
    pub patterns: Vec<Pattern>,
    /// The data table its patterns iterate over (`table`), checked to exist.
    pub table: Option<DataName>,
    /// The rest of the enforcement (rows, says, unless, records, installs, prose, ignore_case).
    pub options: Section,
    /// Stand-in policy.
    pub stand_in: StandIn,
}

/// A `tool` enforcement: diagnostics of a tool's audit (spec 04, 06).
#[derive(Debug, Clone)]
pub struct ToolCheck {
    /// The tool, known to the catalog and auditable.
    pub tool: ToolId,
    /// Its diagnostics the rule enforces, as the tool names them now (renames resolved by forge-tools).
    pub codes: Vec<String>,
    /// Settings the rule needs in the tool's configuration.
    pub settings: Map<String, Value>,
    /// Options of the codes that take some, by code.
    pub options: Map<String, Value>,
}

/// The `keys` operations (spec 04 Formats).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyOp {
    /// `no-new-entries`.
    NoNewEntries,
    /// `no-removed-entries`.
    NoRemovedEntries,
    /// `coverage-by-prefix`.
    CoverageByPrefix,
    /// `stays-on`.
    StaysOn,
    /// `stays-off`.
    StaysOff,
    /// `unchanged`.
    Unchanged,
    /// `no-loosen`.
    NoLoosen,
    /// `at-least`.
    AtLeast,
    /// `version-at-least`.
    VersionAtLeast,
    /// `contains-any`.
    ContainsAny,
    /// `satisfies`.
    Satisfies,
    /// `same-major`.
    SameMajor,
    /// `in-set`.
    InSet,
}

/// Whether a key must be present or absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Presence {
    /// It must be present.
    Required,
    /// It must be absent.
    Forbidden,
}

/// What a `keys` assertion checks: an operation, or presence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCheck {
    /// An operation on the value.
    Op(KeyOp),
    /// Presence (`present:`).
    Present(Presence),
}

/// One `keys` assertion.
#[derive(Debug, Clone)]
pub struct KeyAssert {
    /// The key paths, the first present one read.
    pub keys: Vec<String>,
    /// What it checks.
    pub check: KeyCheck,
    /// The finding's message.
    pub says: Template,
    /// The operation's and entry's parameters, as validated.
    pub params: Section,
}

/// A `keys` enforcement.
#[derive(Debug, Clone)]
pub struct Keys {
    /// The files read (`files`, `config`, `pick`, `absent`).
    pub files: Section,
    /// The tool whose configuration is read (`config`).
    pub config: Option<ToolId>,
    /// The setup action whose write the assertions guard (`setup`).
    pub setup: Option<(SetupId, ActionId)>,
    /// The assertions.
    pub asserts: Vec<KeyAssert>,
}

/// A `files` enforcement's form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilesForm {
    /// Changing one file needs another to change.
    Pair,
    /// Files that must not change.
    Immutable,
    /// Files that must not exist.
    Forbidden,
    /// A new name needs related files.
    Related,
}

/// The phase a run or a file check belongs to (spec 04, 08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Phase {
    /// Formatting.
    Format,
    /// Linting.
    Lint,
    /// Generated code.
    Codegen,
    /// Type checking.
    Typecheck,
    /// Migrations.
    Migration,
    /// Tests.
    Test,
}

/// What a check compares against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseRef {
    /// The state before the change.
    Change,
    /// The branch's merge base.
    Branch,
}

/// Which files a run's `files` action gets (04.129).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilesVia {
    /// The run's files themselves.
    Changed,
    /// The run's files mapped through the `related` entry of this data.
    Data(DataName),
    /// None: the tool finds the change's files itself.
    Tool,
}

/// A `files` enforcement.
#[derive(Debug, Clone)]
pub struct FilesCheck {
    /// Its form.
    pub form: FilesForm,
    /// Its phase, if ordered with runs.
    pub phase: Option<Phase>,
    /// What it compares against.
    pub base: BaseRef,
    /// The finding's message.
    pub says: Template,
    /// The selection (`files`, `matching`, `content`, `compare`) and the form's fields, as validated.
    pub spec: Section,
}

/// An engine function a run may call (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineFunction {
    /// `lock-sync`: the lock agrees with the manifests.
    LockSync,
    /// `lock-updated`: a manifest change came with a lock change.
    LockUpdated,
    /// `test-edits`: tests were not weakened.
    TestEdits,
}

impl EngineFunction {
    /// Every function.
    pub const ALL: [EngineFunction; 3] =
        [EngineFunction::LockSync, EngineFunction::LockUpdated, EngineFunction::TestEdits];

    /// The name as written.
    pub fn as_str(self) -> &'static str {
        match self {
            EngineFunction::LockSync => "lock-sync",
            EngineFunction::LockUpdated => "lock-updated",
            EngineFunction::TestEdits => "test-edits",
        }
    }
}

/// What a run or a fix executes.
#[derive(Debug, Clone)]
pub enum Action {
    /// A tool operation (the tool declares the operation and its parameters).
    Tool {
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
        /// Its arguments, one per declared parameter (or more with `rest`).
        args: Vec<String>,
    },
    /// An engine function.
    Function {
        /// The function.
        function: EngineFunction,
        /// Its arguments.
        with: Map<String, Value>,
    },
    /// A `check` pack extension.
    Extension {
        /// The extension.
        code: CodeRef<kind::Check>,
        /// Its arguments.
        with: Map<String, Value>,
    },
    /// A shell command.
    Shell {
        /// The script.
        script: String,
        /// The tools it runs (put on its PATH).
        tools: Vec<ToolId>,
        /// The reader of its output, `<tool>.<reader>`, if any.
        read: Option<(ToolId, String)>,
    },
}

/// A `run` enforcement.
#[derive(Debug, Clone)]
pub struct RunCheck {
    /// Its phase.
    pub phase: Phase,
    /// What runs on the whole project.
    pub whole: Action,
    /// What runs on the changed files, if it can.
    pub files: Option<Action>,
    /// What runs to format from stdin.
    pub format_stdin: Option<Action>,
    /// Files whose change triggers it; empty: any change in scope.
    pub when_changed: FilePatterns,
    /// Configuration files whose change triggers a whole run.
    pub config_files: FilePatterns,
    /// Its timeout.
    pub timeout: Duration,
    /// What it compares against.
    pub base: BaseRef,
    /// Where it runs, at run time.
    pub when: Condition<Run>,
    /// Which files its `files` action gets.
    pub files_via: FilesVia,
    /// The rest (`fail_on_warnings`), as validated.
    pub options: Section,
}

/// One enforcement of a rule.
#[derive(Debug, Clone)]
pub enum Enforcement {
    /// `ast-grep`.
    AstGrep(AstGrep),
    /// `grep`.
    Grep(Grep),
    /// `tool`.
    Tool(ToolCheck),
    /// `keys`.
    Keys(Keys),
    /// `files`.
    Files(FilesCheck),
    /// `run`.
    Run(Box<RunCheck>),
}

/// A rule's fix.
#[derive(Debug, Clone)]
pub struct Fix {
    /// What applies it.
    pub apply: Action,
    /// What checks it applied.
    pub check: Option<Action>,
    /// The rest (`when_changed`, `requires`, `unless_new_dependency`, `applied`, `needed`, `reports`).
    pub options: Section,
}

/// A rule's hint to the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    /// No hint.
    None,
    /// A hint text.
    Text(String),
    /// The hint tells the agent it may accept the finding (`accept_hint: true`).
    Accept,
    /// Both.
    TextAndAccept(String),
}

/// A rule test case.
#[derive(Debug, Clone)]
pub enum RuleCase {
    /// One file's text, written at the rule's scope: its one literal path (04.83).
    Text {
        /// The path.
        path: String,
        /// The text.
        text: String,
        /// The tool code the audit expects, if named.
        code: Option<String>,
    },
    /// Files written over a committed head.
    Fixture {
        /// Files committed first.
        head: BTreeMap<String, String>,
        /// Files written over them.
        files: BTreeMap<String, String>,
        /// The tool code the audit expects, if named.
        code: Option<String>,
    },
}

/// A dependency a rule's tests install.
#[derive(Debug, Clone)]
pub struct TestDep {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The package.
    pub name: String,
    /// The version.
    pub version: String,
}

/// A rule's tests.
#[derive(Debug, Clone, Default)]
pub struct RuleTests {
    /// Cases that must give a finding.
    pub matching: Vec<RuleCase>,
    /// Cases that must give none.
    pub not_matching: Vec<RuleCase>,
    /// Dependencies installed for the cases.
    pub deps: Vec<TestDep>,
}

/// A rule (spec 04).
#[derive(Debug, Clone)]
pub struct Rule {
    /// Its id.
    pub id: RuleId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what it requires.
    pub description: String,
    /// The files it judges.
    pub scope: Scope,
    /// Where it applies, at run time.
    pub when: Condition<Run>,
    /// What is said where `when` does not hold; `None`: nothing.
    pub unmet: Option<String>,
    /// How bad its findings are.
    pub severity: Severity,
    /// Its enforcements, never empty.
    pub enforce: Vec<Enforcement>,
    /// Its fix.
    pub fix: Option<Fix>,
    /// Its hint.
    pub hint: Hint,
    /// Who reviews an accepted finding; `None`: anyone.
    pub review: Option<String>,
    /// Items it replaces.
    pub replaces: Vec<RuleId>,
    /// Its tests.
    pub tests: RuleTests,
}

// ---------------------------------------------------------------------------------------------------------------
// Policies

/// What a permission, guard or behaviour decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decision {
    /// Refused.
    Deny,
    /// The person is asked.
    Ask,
}

/// How a permission reaches Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Via {
    /// Written into settings.
    Settings,
    /// Decided by Forge's hook.
    Hook,
}

/// A permission rule (`Tool(specifier)`).
#[derive(Debug, Clone)]
pub struct Permission {
    /// The decision.
    pub decision: Decision,
    /// The permission rule as Claude Code reads it.
    pub rule: String,
    /// How it is delivered.
    pub via: Via,
    /// Why, for the agent.
    pub reason: Option<String>,
}

/// An engine decider a guard may name (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decider {
    /// `ephemeral-exec`.
    EphemeralExec,
    /// `package-add`.
    PackageAdd,
    /// `package-manager`.
    PackageManager,
    /// `pre-turn-changes`.
    PreTurnChanges,
}

impl Decider {
    /// The decision an entry naming it gives (04.111).
    pub fn decision(self) -> Decision {
        match self {
            Decider::EphemeralExec | Decider::PackageAdd => Decision::Ask,
            Decider::PackageManager | Decider::PreTurnChanges => Decision::Deny,
        }
    }

    /// Whether it reads a fact (`fact`, 04.114): only `package-manager` does, and it needs one.
    pub fn reads_fact(self) -> bool {
        matches!(self, Decider::PackageManager)
    }

    /// Its name in a policy file.
    pub fn as_str(self) -> &'static str {
        match self {
            Decider::EphemeralExec => "ephemeral-exec",
            Decider::PackageAdd => "package-add",
            Decider::PackageManager => "package-manager",
            Decider::PreTurnChanges => "pre-turn-changes",
        }
    }
}

/// An engine decider a guard names, with the fact it reads.
#[derive(Debug, Clone)]
pub struct DeciderRef {
    /// The decider.
    pub decider: Decider,
    /// The fact it reads.
    pub fact: Option<crate::ids::FactName>,
}

/// What a guard matches: commands by structure, an engine decider, or commands the decider then judges.
#[derive(Debug, Clone)]
pub enum GuardMatch {
    /// Commands, by structure (any of them).
    Commands(Vec<Section>),
    /// An engine decider alone.
    Decider(DeciderRef),
    /// The commands, then the decider on them.
    CommandsDecided(Vec<Section>, DeciderRef),
}

/// A command guard.
#[derive(Debug, Clone)]
pub struct Guard {
    /// The decision.
    pub decision: Decision,
    /// What it matches.
    pub matches: GuardMatch,
    /// Why, for the agent.
    pub reason: Option<String>,
}

/// The operating systems a sandbox entry or note applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    /// macOS.
    Macos,
    /// Linux.
    Linux,
}

/// A sandbox value: literal, or found on the machine by a `sandbox-value` extension.
#[derive(Debug, Clone)]
pub enum SandboxValue {
    /// The value as written.
    Literal(Value),
    /// `{name}`: a `sandbox-value` extension finds it.
    Found(CodeRef<kind::SandboxValue>),
}

/// A sandbox setting.
#[derive(Debug, Clone)]
pub struct SandboxEntry {
    /// The dotted key under Claude Code's `sandbox` settings.
    pub key: String,
    /// The value.
    pub value: SandboxValue,
    /// The OS it applies to; `None`: every OS.
    pub os: Option<Os>,
}

/// A note shown on one OS.
#[derive(Debug, Clone)]
pub struct OsNote {
    /// The OS.
    pub os: Os,
    /// The note.
    pub says: String,
}

/// A behaviour policy: a decision on a pattern of calls within a session (spec 04 Behaviour).
#[derive(Debug, Clone)]
pub struct Behaviour {
    /// The decision.
    pub decision: Decision,
    /// The counters, resets, gaps, decided calls and quiet period, as validated.
    pub spec: Section,
}

/// A policy test case.
#[derive(Debug, Clone)]
pub struct PolicyCase(pub Section);

/// A policy's tests.
#[derive(Debug, Clone, Default)]
pub struct PolicyTests {
    /// Cases decided by the policy.
    pub matching: Vec<PolicyCase>,
    /// Cases left alone.
    pub not_matching: Vec<PolicyCase>,
}

/// What a policy holds: permissions, guards and sandbox entries together, or a behaviour alone.
#[derive(Debug, Clone)]
pub enum PolicyBody {
    /// Settings-level controls.
    Controls {
        /// Permission rules.
        permissions: Vec<Permission>,
        /// Command guards.
        guards: Vec<Guard>,
        /// Sandbox entries.
        sandbox: Vec<SandboxEntry>,
    },
    /// A behaviour.
    Behaviour(Behaviour),
}

/// A policy (spec 04).
#[derive(Debug, Clone)]
pub struct Policy {
    /// Its id (one namespace with rules).
    pub id: RuleId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what it guards.
    pub description: String,
    /// Where it applies, at plan time.
    pub when: Condition<Plan>,
    /// Who reviews a decided call; `None`: anyone.
    pub review: Option<String>,
    /// Its body.
    pub body: PolicyBody,
    /// Notes per OS.
    pub os_notes: Vec<OsNote>,
    /// Its tests.
    pub tests: PolicyTests,
    /// Items it replaces.
    pub replaces: Vec<RuleId>,
}

// ---------------------------------------------------------------------------------------------------------------
// Capabilities

/// How a capability reaches the agent (spec 05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Deliver {
    /// Injected when selected.
    Inject,
    /// Offered for the agent to read.
    OnDemand,
}

/// A capability (spec 05).
#[derive(Debug, Clone)]
pub struct Capability {
    /// Its id.
    pub id: CapabilityId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what it teaches.
    pub description: String,
    /// The phrases the selector matches prompts against, never empty.
    pub relevant: Vec<String>,
    /// The selector's threshold; `None`: the selector's default.
    pub threshold: Option<f64>,
    /// How it is delivered.
    pub deliver: Deliver,
    /// The text.
    pub text: String,
    /// Where it applies, at plan time.
    pub when: Condition<Plan>,
    /// Tools it needs available.
    pub needs_tools: Vec<ToolId>,
    /// Capabilities it yields to when both are selected.
    pub yields_to: Vec<CapabilityId>,
    /// Prompts that must select it.
    pub selected: Vec<String>,
    /// Prompts that must not.
    pub not_selected: Vec<String>,
    /// Items it replaces.
    pub replaces: Vec<CapabilityId>,
}

// ---------------------------------------------------------------------------------------------------------------
// Setups

/// A package a setup action adds.
#[derive(Debug, Clone)]
pub struct PackageSpec {
    /// The name.
    pub name: String,
    /// The range; `None`: the latest.
    pub version: Option<VersionRange>,
}

/// What one setup action does (spec 05): exactly one kind.
#[derive(Debug, Clone)]
pub enum SetupStep {
    /// Sets keys of a TOML table.
    Toml(Section),
    /// Sets a JSON value at a pointer.
    Json(Section),
    /// Adds a YAML list entry.
    Yaml(Section),
    /// Sets INI keys.
    Ini(Section),
    /// Adds ignore patterns.
    Ignore(Section),
    /// Sets a tool's settings in its configuration.
    ToolConfig {
        /// The tool.
        tool: ToolId,
        /// The settings.
        settings: Map<String, Value>,
    },
    /// Adds packages through the unit's package manager.
    AddPackages(Vec<PackageSpec>),
    /// Adds a tool as a project dependency.
    AddTool(ToolId),
    /// Writes a template of the setup.
    Template {
        /// The file written.
        file: String,
        /// The template's path in the setup's directory.
        template: String,
    },
    /// Runs a tool operation.
    Operation {
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
        /// The file it creates, if any.
        creates: Option<String>,
    },
    /// Deletes a file.
    Delete(String),
    /// Runs a `setup-action` extension.
    Extension {
        /// The extension.
        code: CodeRef<kind::SetupAction>,
        /// Its argument.
        value: Value,
    },
}

/// One action of a setup.
#[derive(Debug, Clone)]
pub struct SetupAction {
    /// Its id, if later actions or `keys` enforcements name it.
    pub id: Option<ActionId>,
    /// Where it applies, at plan time (may name rules).
    pub when: Condition<Plan>,
    /// Actions it runs after.
    pub after: Vec<ActionId>,
    /// One line: what it does.
    pub what: String,
    /// Why.
    pub why: Option<String>,
    /// What is said when it fails.
    pub failed: Option<String>,
    /// The step.
    pub step: SetupStep,
}

/// A setup (spec 05).
#[derive(Debug, Clone)]
pub struct Setup {
    /// Its id.
    pub id: SetupId,
    /// Where it was read.
    pub provenance: Provenance,
    /// Its title.
    pub title: String,
    /// Its order among setups (lower first).
    pub order: i64,
    /// Where it applies, at plan time (may name rules).
    pub when: Condition<Plan>,
    /// Why it is offered.
    pub why: Option<String>,
    /// Its actions, never empty.
    pub actions: Vec<SetupAction>,
    /// Its templates, by path relative to its directory.
    pub templates: BTreeMap<String, Content>,
    /// Items it replaces.
    pub replaces: Vec<SetupId>,
}

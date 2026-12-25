//! Packs and the items they hold that the plan decides: rules, policies, capabilities, setups (spec 02, 04, 05).

use std::collections::BTreeMap;
use std::time::Duration;

use forge_core::keypath::Segments;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::fields::{OneOrMany, or_default, some_one_or_many};
use crate::hook::Saved;
use crate::ids::{
    ActionId, CapabilityId, CatalogueId, DataName, EcosystemId, FactName, LanguageId, OpName, PackId, RuleId, SetupId,
    ToolId,
};
use crate::model::Provenance;
use crate::model::ast::AstRule;
use crate::model::code::{Builtin, BuiltinRef, CodeRef, Reads, kind};
use crate::model::condition::{Condition, Plan, Run};
use crate::model::files::FilesCheck;
use crate::model::grep::Grep;
use crate::model::guard::{Behaviour, CommandMatcher};
use crate::model::keys::Keys;
use crate::model::setup::{ActionHole, IgnoreEdit, IniEdit, JsonEdit, TomlEdit, WhyHole, YamlEdit};
use crate::model::shell::Script;
use crate::model::values::FilePatterns;

// ---------------------------------------------------------------------------------------------------------------
// Packs

/// Which plan: a repository's, or the user level's, where no pack is active (02.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// Project-level plans.
    Project,
    /// User-level plans (`~/.claude`).
    User,
}

/// Text the agent reads while the pack is active (spec 05).
#[derive(Debug, Clone)]
pub struct Norm {
    /// The text.
    pub text: String,
    /// Where in the pack's units it applies; absent `when`: everywhere the pack is.
    pub when: Condition<Plan>,
    /// The tools it is about: outside their tool files' span it does not hold (06.158).
    pub tools: Vec<ToolId>,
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
    pub(crate) fn schema(&self) -> &Value {
        &self.0
    }

    /// Whether it declares `key`: each segment a property of the object above it.
    pub(crate) fn declares(&self, key: &Segments) -> bool {
        key.segments().iter().try_fold(&self.0, |at, name| at.get("properties")?.get(name)).is_some()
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
    /// Its own condition: active where its parent is and it holds (02.9–02.11).
    pub when: Condition<Plan>,
    /// Its norms.
    pub norms: Vec<Norm>,
    /// The shape of its `forge.yaml` settings section; `None`: it takes no settings.
    pub(crate) settings: Option<Shape>,
    /// Tool diagnostics it switches off.
    pub tool_off: Vec<ToolOff>,
    /// Its parent pack.
    pub parent: Option<PackId>,
    /// Its moves to what Forge prefers that no tool file holds (05.107); the loader has made each a norm and a
    /// capability.
    pub(crate) migrations: Vec<Migration>,
}

/// A move to what Forge prefers (05.107): where `when` holds, the project is on `from`.
#[derive(Debug, Clone)]
pub struct Migration {
    /// Its name: the guide is the capability `<pack>/migrate-<name>`.
    pub(crate) name: String,
    /// What the project uses.
    pub(crate) from: String,
    /// What Forge prefers.
    pub(crate) to: String,
    /// Where the project is on `from`.
    pub(crate) when: Condition<Plan>,
    /// The tools its norm is about; a move is not gated by a span (it is for the releases outside it too).
    pub(crate) tools: Vec<ToolId>,
    /// The move.
    pub(crate) guide: crate::model::tool_release::Guide,
}

// ---------------------------------------------------------------------------------------------------------------
// Rules

/// How bad a rule's finding is (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Severity {
    /// Blocks the turn until fixed or accepted.
    #[default]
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
    /// Only the files no formatter rule active in the unit judges (`unformatted: true`, 04.132).
    pub unformatted: bool,
}

/// What a pattern enforcement counts (spec 04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum PatternMode {
    /// Every match in a changed region is a finding.
    #[default]
    Forbid,
    /// The match count in a file must not grow.
    NoIncrease,
    /// The match count in a file must not shrink.
    NoDecrease,
}

/// A type question an `ast-grep` metavariable must answer (`where`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TypeTest {
    /// The metavariable's inferred type is one of these.
    #[serde(deserialize_with = "crate::wire::one_or_many")]
    #[schemars(with = "crate::wire::OneOrMany<TypeSpec>")]
    Type(Vec<TypeSpec>),
    /// The metavariable's declared type is one of these.
    #[serde(deserialize_with = "crate::wire::one_or_many")]
    #[schemars(with = "crate::wire::OneOrMany<TypeSpec>")]
    Declared(Vec<TypeSpec>),
    /// The metavariable resolves to a deprecated symbol.
    #[serde(deserialize_with = "crate::wire::marker_unit")]
    #[schemars(with = "crate::wire::True")]
    Deprecated,
}

/// A type or declaration a `where` test names: `{package, module, name}`, each any of its values; an empty part
/// matches any.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeSpec {
    /// The packages.
    #[serde(default, deserialize_with = "crate::wire::one_or_many")]
    #[schemars(with = "Option<crate::wire::OneOrMany<String>>")]
    pub package: Vec<String>,
    /// The modules (or prefixes by whole segments).
    #[serde(default, deserialize_with = "crate::wire::one_or_many")]
    #[schemars(with = "Option<crate::wire::OneOrMany<String>>")]
    pub module: Vec<String>,
    /// The names.
    #[serde(default, deserialize_with = "crate::wire::one_or_many")]
    #[schemars(with = "Option<crate::wire::OneOrMany<String>>")]
    pub name: Vec<String>,
}

/// A dependency an enforcement needs installed to judge (`needs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The package.
    pub name: String,
}

/// An `ast-grep` enforcement: a structural pattern, compiled for the rule's language at load (04.22).
#[derive(Debug, Clone)]
pub struct AstGrep {
    /// What it counts.
    pub mode: PatternMode,
    /// What it matches.
    pub rule: AstRule,
    /// Type tests by metavariable.
    pub where_: Vec<(String, TypeTest)>,
    /// Dependencies it needs.
    pub needs: Vec<Need>,
    /// Whether it may judge as a stand-in for a tool in effect (`stand_in: true`).
    pub(crate) stand_in: bool,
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

/// The phase a run or a file check belongs to (spec 04, 08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum BaseRef {
    /// The state before the change.
    #[default]
    Change,
    /// The branch's merge base.
    Branch,
}

/// Which files a run's `files` action gets (04.129).
#[derive(Debug, Clone)]
pub enum FilesVia {
    /// The run's files themselves.
    Changed,
    /// The run's files mapped through the `related` entry of this data, read into its rules.
    Data(DataName, Vec<crate::model::files::RelatedRule>),
    /// None: the tool finds the change's files itself.
    Tool,
}

/// Which of a tool operation's findings a rule takes, and as what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Takes {
    /// Those of these codes; `None`: every one.
    pub codes: Option<Vec<String>>,
    /// Those the base did not have (06.83).
    pub only_new: bool,
    /// One about a file the base did not have is advice.
    pub new_file_advice: bool,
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
        /// Which of its findings the rule takes.
        takes: Takes,
    },
    /// An engine function (04.72).
    Function {
        /// The function.
        function: BuiltinRef,
        /// Its arguments.
        with: Map<String, Value>,
    },
    /// A `check` pack extension.
    Extension {
        /// The extension.
        code: CodeRef<kind::Check>,
        /// What it reads.
        reads: Reads,
        /// Its arguments.
        with: Map<String, Value>,
        /// The tools its code entry declares.
        tools: Vec<ToolId>,
    },
    /// A shell command (04.73).
    Shell(Script),
}

impl Action {
    /// Whether it reads only what a change does (08.28): a function or an extension whose code is given the change.
    fn reads_a_change(&self) -> bool {
        let reads = match self {
            Action::Function { function, .. } => match function.builtin() {
                Builtin::Function { reads, .. } => reads,
                Builtin::Decider { .. } => Reads::Tree,
            },
            Action::Extension { reads, .. } => *reads,
            Action::Tool { .. } | Action::Shell(_) => Reads::Tree,
        };
        reads == Reads::Change
    }

    /// Every tool it runs: a tool operation's tool, those of a shell command, those an extension's code entry declares.
    pub(crate) fn tools(&self) -> Vec<&ToolId> {
        match self {
            Action::Tool { tool, .. } => vec![tool],
            Action::Shell(script) => script.tools().collect(),
            Action::Extension { tools, .. } => tools.iter().collect(),
            Action::Function { .. } => Vec::new(),
        }
    }

    /// Whether it is an operation of `tool` itself, whose output gives the tool's diagnostics.
    pub fn is_run_of(&self, tool: &ToolId) -> bool {
        matches!(self, Action::Tool { tool: t, .. } if t == tool)
    }

    /// The pack of the extension it runs.
    pub fn extension_pack(&self) -> Option<&PackId> {
        match self {
            Action::Extension { code, .. } => Some(code.pack()),
            Action::Tool { .. } | Action::Function { .. } | Action::Shell(_) => None,
        }
    }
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
    /// Its own time limit; `None`: the run policy's.
    pub timeout: Option<Duration>,
    /// Where it runs, at run time.
    pub when: Condition<Run>,
    /// Which files its `files` action gets.
    pub files_via: FilesVia,
    /// Warnings fail it too (`fail_on_warnings: true`).
    pub fail_on_warnings: bool,
}

impl RunCheck {
    /// The action run on the changed files: its `files` action, else its `whole` one.
    pub fn files_action(&self) -> &Action {
        self.files.as_ref().unwrap_or(&self.whole)
    }

    /// Its actions: `whole`, then `files` and `format_stdin` where given.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        std::iter::once(&self.whole).chain(&self.files).chain(&self.format_stdin)
    }
}

/// One enforcement of a rule.
#[derive(Debug, Clone)]
pub enum Enforcement {
    /// `ast-grep`.
    AstGrep(AstGrep),
    /// `grep`.
    Grep(Box<Grep>),
    /// `tool`.
    Tool(ToolCheck),
    /// `keys`.
    Keys(Keys),
    /// `files`.
    Files(Box<FilesCheck>),
    /// `run`.
    Run(Box<RunCheck>),
}

/// The tools whose type service `enforcements` need (06.126, 06.155): `language`'s type-service tool when one of
/// them asks a code question (an `ast-grep` `where`) or a `typecheck` run of a language a type-service tool serves,
/// then each tool one of them calls an operation of that a server serves.
pub fn type_tools<'e>(
    language: Option<&'e crate::model::ecosystem::Language>,
    enforcements: &[&'e Enforcement],
    catalog: &'e crate::Catalog,
) -> Vec<&'e ToolId> {
    let types = language.and_then(|l| l.types.as_ref());
    let asks = enforcements.iter().any(|e| e.asks_types(types.is_some()));
    let served = enforcements.iter().flat_map(|e| e.served_tools(catalog));
    let mut out: Vec<&ToolId> = Vec::new();
    for tool in types.filter(|_| asks).into_iter().chain(served) {
        if !out.contains(&tool) {
            out.push(tool);
        }
    }
    out
}

impl Enforcement {
    /// Whether it compares the change with its base, so that it does not apply where there is no base (04
    /// Definitions, 08.28): a ratchet pattern (`no-increase`, `no-decrease`), a `keys` comparison, a `files` pair or
    /// immutable, a `run` whose function reads only the change.
    pub fn compares_with_base(&self) -> bool {
        match self {
            Enforcement::Grep(g) => g.mode != PatternMode::Forbid,
            Enforcement::AstGrep(a) => a.mode != PatternMode::Forbid,
            Enforcement::Keys(k) => k.compares_with_base(),
            Enforcement::Files(f) => f.form.compares_with_base(),
            Enforcement::Run(r) => r.whole.reads_a_change(),
            Enforcement::Tool(_) => false,
        }
    }

    /// Its name as written (`ast-grep`, `grep`, `tool`, `keys`, `files`, `run`).
    pub fn kind(&self) -> &'static str {
        match self {
            Enforcement::AstGrep(_) => "ast-grep",
            Enforcement::Grep(_) => "grep",
            Enforcement::Tool(_) => "tool",
            Enforcement::Keys(_) => "keys",
            Enforcement::Files(_) => "files",
            Enforcement::Run(_) => "run",
        }
    }

    /// The step of a check run its jobs belong to (08.19); `None` for a `tool` enforcement, which runs nothing by
    /// itself.
    pub fn step(&self) -> Option<Step> {
        let pattern = |mode| match mode {
            PatternMode::Forbid => Step::Patterns,
            PatternMode::NoIncrease | PatternMode::NoDecrease => Step::Ratchets,
        };
        match self {
            Enforcement::Grep(g) => Some(pattern(g.mode)),
            Enforcement::AstGrep(a) => Some(pattern(a.mode)),
            Enforcement::Run(r) => Some(Step::Phase(r.phase)),
            Enforcement::Files(f) => Some(Step::Phase(f.phase)),
            Enforcement::Keys(_) => Some(Step::Ratchets),
            Enforcement::Tool(_) => None,
        }
    }

    /// A `tool` enforcement's tool and codes.
    pub fn tool_check(&self) -> Option<&ToolCheck> {
        match self {
            Enforcement::Tool(t) => Some(t),
            _ => None,
        }
    }

    /// An `ast-grep` enforcement.
    pub fn ast_grep(&self) -> Option<&AstGrep> {
        match self {
            Enforcement::AstGrep(a) => Some(a),
            _ => None,
        }
    }

    /// A `run` enforcement.
    pub fn run(&self) -> Option<&RunCheck> {
        match self {
            Enforcement::Run(r) => Some(r),
            _ => None,
        }
    }

    /// A `keys` enforcement.
    pub fn keys(&self) -> Option<&Keys> {
        match self {
            Enforcement::Keys(k) => Some(k),
            _ => None,
        }
    }

    /// Whether it is a `run` of this phase.
    pub fn runs_phase(&self, phase: Phase) -> bool {
        self.run().is_some_and(|r| r.phase == phase)
    }

    /// The actions it runs: a `run`'s (`whole`, `files`, `format_stdin`); none for the others.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.run().into_iter().flat_map(RunCheck::actions)
    }

    /// The tools of `catalog` whose server answers an operation it runs (06.155): its actions' served operations,
    /// and a `tool` enforcement's tool when one of its operations is served (it runs the run a rule lends it, 04.43).
    pub fn served_tools<'e>(&'e self, catalog: &'e crate::Catalog) -> impl Iterator<Item = &'e ToolId> {
        let served = move |tool: &ToolId, op: Option<&OpName>| {
            catalog.tool(tool).is_some_and(|t| match op {
                Some(op) => t.is_served(op.as_str()),
                None => t.operations.values().any(|o| o.served.is_some()),
            })
        };
        let actions = self.actions().filter_map(move |a| match a {
            Action::Tool { tool, op, .. } if served(tool, Some(op)) => Some(tool),
            _ => None,
        });
        self.tool_check().map(|t| &t.tool).filter(move |t| served(t, None)).into_iter().chain(actions)
    }

    /// Every tool it runs (06.101): a `tool` enforcement's tool, its actions' tools.
    pub fn tools(&self) -> Vec<&ToolId> {
        self.tool_check().map(|t| &t.tool).into_iter().chain(self.actions().flat_map(Action::tools)).collect()
    }

    /// Whether it asks its unit's type service (06.126): an `ast-grep` `where`, or a `typecheck` run when its
    /// language has a type service (`served`).
    pub fn asks_types(&self, served: bool) -> bool {
        match self {
            Enforcement::AstGrep(a) => !a.where_.is_empty(),
            Enforcement::Run(r) => served && r.phase == Phase::Typecheck,
            Enforcement::Grep(_) | Enforcement::Tool(_) | Enforcement::Keys(_) | Enforcement::Files(_) => false,
        }
    }

    /// Whether it judges only as a stand-in for a `tool` enforcement in effect (`stand_in: true`, 04.42).
    pub fn stand_in(&self) -> bool {
        matches!(self, Enforcement::AstGrep(a) if a.stand_in)
    }

    /// Its own run-time condition (a `run`'s `when`).
    pub fn when(&self) -> Option<&Condition<Run>> {
        self.run().map(|r| &r.when)
    }

    /// What it compares against, when it says (`files`).
    pub fn base(&self) -> Option<BaseRef> {
        match self {
            Enforcement::Files(f) => Some(f.base),
            _ => None,
        }
    }

    /// Whether it reads every role of its unit (`keys`, `files`).
    pub fn reads_roles(&self) -> bool {
        matches!(self, Enforcement::Keys(_) | Enforcement::Files(_))
    }

    /// Whether it reads its unit's data: `keys`, `files`, or a run whose `files` action maps through data.
    pub fn reads_unit_data(&self) -> bool {
        self.reads_roles() || self.run().is_some_and(|r| matches!(r.files_via, FilesVia::Data(..)))
    }
}

/// A step of a check run (08.19): ratchets, patterns, then each phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    /// Every ratchet-mode pattern.
    Ratchets,
    /// Every `forbid`-mode pattern.
    Patterns,
    /// One phase.
    Phase(Phase),
}

impl Step {
    /// Every step, in run order (08.19).
    pub const ORDER: [Step; 8] = [
        Step::Ratchets,
        Step::Patterns,
        Step::Phase(Phase::Format),
        Step::Phase(Phase::Lint),
        Step::Phase(Phase::Codegen),
        Step::Phase(Phase::Typecheck),
        Step::Phase(Phase::Migration),
        Step::Phase(Phase::Test),
    ];
}

/// A rule's fix.
#[derive(Debug, Clone)]
pub struct Fix {
    /// What applies it.
    pub apply: Action,
    /// Its result is the rule's lint result after an edit (`reports: true`, 04.81).
    pub reports: bool,
}

impl Fix {
    /// Its actions.
    pub(crate) fn actions(&self) -> impl Iterator<Item = &Action> {
        std::iter::once(&self.apply)
    }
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
    },
    /// Files written over a committed head.
    Fixture {
        /// Files committed first.
        head: BTreeMap<String, String>,
        /// Files written over them.
        files: BTreeMap<String, String>,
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
    /// Cases where its tool fails, each with what the failure must say (06.73).
    pub failing: Vec<(RuleCase, String)>,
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
    /// The line the agent reads after its findings (04.18).
    pub hint: Option<String>,
    /// Who reviews an accepted finding; `None`: anyone.
    pub review: Option<String>,
    /// Items it replaces.
    pub replaces: Vec<RuleId>,
    /// The tools it is about without running them (`tools`, 06.158).
    pub(crate) tools: Vec<ToolId>,
    /// Its tests.
    pub tests: RuleTests,
}

impl Rule {
    /// Every tool it runs: its enforcements', its fix's.
    pub fn tools_run(&self) -> impl Iterator<Item = &ToolId> {
        let enforced = self.enforce.iter().flat_map(Enforcement::tools);
        enforced.chain(self.fix.iter().flat_map(Fix::actions).flat_map(Action::tools))
    }

    /// Every tool it runs or is about: those it runs, and its `tools` (06.158).
    pub fn all_tools(&self) -> impl Iterator<Item = &ToolId> {
        self.tools_run().chain(&self.tools)
    }

    /// Every action it runs: its `run` enforcements' and its fix's.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.enforce.iter().flat_map(Enforcement::actions).chain(self.fix.iter().flat_map(Fix::actions))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Policies

use crate::model::permission::{Decision, PermissionRule};

/// How a permission reaches Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum Via {
    /// Written into settings.
    #[default]
    Settings,
    /// Decided by Forge's hook.
    Hook,
}

/// A permission rule (`Tool(specifier)`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    /// The decision.
    pub decision: Decision,
    /// The permission rule as Claude Code reads it: `Tool` or `Tool(specifier)`.
    pub rule: PermissionRule,
    /// How it is delivered.
    #[serde(default)]
    pub via: Via,
    /// Why, for the agent.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub reason: Option<String>,
}

/// A command guard: a command, a decider of its decision, or both.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    /// The decision.
    pub decision: Decision,
    /// The commands it matches, by structure (any of them); absent: every command of the line.
    #[serde(rename = "command", default, deserialize_with = "some_one_or_many")]
    #[schemars(with = "Option<OneOrMany<CommandMatcher>>")]
    pub commands: Option<Vec<CommandMatcher>>,
    /// The engine decider that judges the matched commands (04.111); absent: matching is enough.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub decider: Option<String>,
    /// The fact the decider reads.
    #[schemars(with = "Option<String>")]
    pub fact: Option<FactName>,
    /// Why, for the agent.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub reason: Option<String>,
}

/// The operating systems a sandbox entry or note applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum Os {
    /// macOS.
    Macos,
    /// Linux.
    Linux,
}

/// A sandbox value: literal, or found on the machine by a `sandbox-value` extension.
#[derive(Debug, Clone, PartialEq)]
pub enum SandboxValue {
    /// The value as written.
    Literal(Value),
    /// `{name}`: a `sandbox-value` extension finds it.
    Found(CodeRef<kind::SandboxValue>),
}

/// A sandbox setting.
#[derive(Debug, Clone)]
pub struct SandboxEntry {
    /// The key path under Claude Code's `sandbox` settings.
    pub key: forge_core::keypath::Segments,
    /// The value.
    pub value: SandboxValue,
    /// The OS it applies to; `None`: every OS.
    pub os: Option<Os>,
}

/// A note shown on one OS.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OsNote {
    /// The OS.
    pub os: Os,
    /// The note.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub says: String,
}

/// A policy test case (04.126): a permission case (`Tool(specifier)`) or a command string; a command run among
/// files; a list of calls.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PolicyCase {
    /// `Tool(specifier)`, or a command.
    Text(String),
    /// A command run in a directory holding files.
    Command(CommandCase),
    /// Calls in order.
    Calls(Vec<CallCase>),
}

/// A command run in a directory holding files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandCase {
    /// The command.
    pub command: String,
    /// The files, by path: their text.
    #[serde(default)]
    pub files: indexmap::IndexMap<String, String>,
}

/// One call of a list.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallCase {
    /// The tool called; absent with `command`.
    pub tool: Option<String>,
    /// The tool's input.
    pub input: Option<Value>,
    /// A command.
    pub command: Option<String>,
    /// Seconds after the previous call.
    #[serde(default)]
    pub after: u64,
}

/// A policy's tests.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyTests {
    /// Cases decided by the policy.
    #[serde(rename = "match", default)]
    pub matching: Vec<PolicyCase>,
    /// Cases left alone.
    #[serde(rename = "no_match", default)]
    pub not_matching: Vec<PolicyCase>,
}

impl std::fmt::Display for PolicyCase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PolicyCase::Text(t) => f.write_str(t),
            PolicyCase::Command(c) => f.write_str(&c.command),
            PolicyCase::Calls(calls) => {
                let each = calls.iter().map(|c| match (&c.command, &c.tool, &c.input) {
                    (Some(cmd), _, _) => cmd.clone(),
                    (None, tool, input) => format!(
                        "{}({})",
                        tool.as_deref().unwrap_or_default(),
                        input.as_ref().map(Value::to_string).unwrap_or_default()
                    ),
                });
                f.write_str(&each.collect::<Vec<_>>().join("; "))
            }
        }
    }
}

/// What a policy judges calls by, as its file writes it: permissions and command guards, or a behaviour alone.
#[derive(Debug, Clone, Deserialize)]
pub struct Judges {
    /// One line: what it guards, the reason of an entry that gives none.
    pub description: String,
    /// Who reviews a decided call; `None`: anyone.
    pub review: Option<String>,
    /// Permission rules.
    #[serde(default, deserialize_with = "or_default")]
    pub permissions: Vec<Permission>,
    /// Command guards.
    #[serde(default, deserialize_with = "or_default")]
    pub guards: Vec<Guard>,
    /// A behaviour.
    pub behaviour: Option<Behaviour>,
}

impl Judges {
    /// What a policy's file, `written`, holds of it.
    pub(crate) fn of_file(written: Value) -> Value {
        const KEYS: [&str; 5] = ["description", "review", "permissions", "guards", "behaviour"];
        let Value::Object(mut fields) = written else { return written };
        fields.retain(|key, _| KEYS.contains(&key.as_str()));
        Value::Object(fields)
    }

    /// Whether it judges no call (a policy made of sandbox entries).
    pub(crate) fn is_empty(&self) -> bool {
        self.permissions.is_empty() && self.guards.is_empty() && self.behaviour.is_none()
    }

    /// Whether it asks: its behaviour, or one of its permissions or guards.
    pub(crate) fn asks(&self) -> bool {
        let decisions = self.permissions.iter().map(|p| p.decision).chain(self.guards.iter().map(|g| g.decision));
        decisions.chain(self.behaviour.iter().map(|b| b.decision)).any(|d| d == Decision::Ask)
    }
}

/// A policy (spec 04).
#[derive(Debug, Clone)]
pub struct Policy {
    /// Its id (one namespace with rules).
    pub id: RuleId,
    /// Where it was read.
    pub provenance: Provenance,
    /// What it judges calls by.
    pub judges: Saved<Judges>,
    /// Where it applies, at plan time.
    pub when: Condition<Plan>,
    /// Its sandbox entries.
    pub sandbox: Vec<SandboxEntry>,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, strum::IntoStaticStr)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Deliver {
    /// Injected when selected.
    Inject,
    /// Offered for the agent to read.
    OnDemand,
}

/// What a capability offers a session: what selects it, and what the agent is given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// The capability's id.
    pub id: CapabilityId,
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
    /// Capabilities it yields to when both are selected.
    pub yields_to: Vec<CapabilityId>,
}

/// A capability (spec 05).
#[derive(Debug, Clone)]
pub struct Capability {
    /// What it offers.
    pub offer: Offer,
    /// Where it was read.
    pub provenance: Provenance,
    /// Where it applies, at plan time.
    pub when: Condition<Plan>,
    /// Items it replaces.
    pub replaces: Vec<CapabilityId>,
    /// The move it guides (05.107), `(from, to)`; `None` for every capability a pack file declares.
    pub moves: Option<(String, String)>,
}

// ---------------------------------------------------------------------------------------------------------------
// Catalogues

/// Which entries a catalogue lists for one path (spec 05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, strum::IntoStaticStr)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Reach {
    /// Every entry of the path's unit.
    Project,
    /// The entries of the path's directory and of every directory above it, in the path's unit.
    Inherited,
}

/// What one entry of a catalogue is (spec 05).
#[derive(Debug, Clone)]
pub struct EntryRule {
    /// What it matches.
    pub rule: AstRule,
    /// The metavariable that names an entry, without `$`.
    pub name: String,
}

/// One test case of a catalogue (05.106).
#[derive(Debug, Clone)]
pub struct CatalogueCase {
    /// The files written, by repository path.
    pub files: BTreeMap<String, String>,
    /// The path whose reach is listed.
    pub at: String,
    /// The entry names in reach of `at`, in order.
    pub lists: Vec<String>,
}

/// A catalogue (spec 05).
#[derive(Debug, Clone)]
pub struct Catalogue {
    /// Its id.
    pub id: CatalogueId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line, agent-facing: what one entry is.
    pub description: String,
    /// The files it reads; its language is always set.
    pub scope: Scope,
    /// What one entry is.
    pub entry: EntryRule,
    /// Which entries a path lists.
    pub reach: Reach,
    /// Where it applies, at plan time.
    pub when: Condition<Plan>,
    /// Its test cases, at least one.
    pub tests: Vec<CatalogueCase>,
    /// Items it replaces.
    pub replaces: Vec<CatalogueId>,
}

// ---------------------------------------------------------------------------------------------------------------
// Setups

/// What one setup action does (spec 05): exactly one kind.
#[derive(Debug, Clone)]
pub enum SetupStep {
    /// Sets keys of a TOML table.
    Toml(TomlEdit),
    /// Sets a JSON value at a pointer.
    Json(JsonEdit),
    /// Adds a YAML key.
    Yaml(YamlEdit),
    /// Sets INI keys.
    Ini(IniEdit),
    /// Adds ignore patterns.
    Ignore(IgnoreEdit),
    /// Adds a tool as a project dependency.
    AddTool(ToolId),
    /// Adds a package as a project dependency (05.83).
    AddPackage {
        /// The package.
        name: String,
        /// Its version requirement in the ecosystem's syntax; empty: any.
        version: String,
    },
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

impl SetupStep {
    /// The one file it edits, relative to the unit (`toml`, `json`, `yaml`, `ini`).
    pub fn file(&self) -> Option<&str> {
        match self {
            SetupStep::Toml(e) => Some(&e.file),
            SetupStep::Json(e) => Some(&e.file),
            SetupStep::Yaml(e) => Some(&e.file),
            SetupStep::Ini(e) => Some(&e.file),
            _ => None,
        }
    }

    /// Each key its file edit writes, with its value as text (`{setup}`, 04.54): a table, and each key it holds.
    pub fn values(&self) -> BTreeMap<Segments, String> {
        fn add(out: &mut BTreeMap<Segments, String>, key: Segments, value: &Value) {
            for (k, v) in value.as_object().into_iter().flatten() {
                add(out, key.child(k), v);
            }
            out.insert(key, forge_core::keypath::text(value));
        }
        let mut out = BTreeMap::new();
        match self {
            SetupStep::Toml(e) => e.keys.iter().for_each(|(k, v)| add(&mut out, Segments::new([k]), v)),
            SetupStep::Json(e) => add(&mut out, e.pointer.clone(), &e.value),
            SetupStep::Yaml(e) => add(&mut out, Segments::new([&e.key]), &e.value),
            SetupStep::Ini(e) => out.extend(e.keys.iter().map(|(k, v)| (Segments::new([k]), v.clone()))),
            _ => {}
        }
        out
    }
}

/// One action of a setup.
#[derive(Debug, Clone)]
pub struct SetupAction {
    /// Its id, if later actions or `keys` enforcements name it.
    pub id: Option<ActionId>,
    /// Where it applies (may name rules; its run atoms are judged on this machine when it is proposed).
    pub when: Condition<Run>,
    /// Actions it runs after.
    pub after: Vec<ActionId>,
    /// One line: what it does.
    pub what: Template<ActionHole>,
    /// Why.
    pub why: Option<String>,
    /// What is said when it fails.
    pub failed: Option<Template<ActionHole>>,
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
    /// Where it applies (may name rules; its run atoms are judged on this machine when it is proposed).
    pub when: Condition<Run>,
    /// Why it is offered.
    pub why: Option<Template<WhyHole>>,
    /// Its actions, never empty.
    pub actions: Vec<SetupAction>,
    /// Its templates' texts, by path relative to its directory.
    pub templates: BTreeMap<String, String>,
    /// Items it replaces.
    pub replaces: Vec<SetupId>,
    /// The kind of dependencies the packages it needs are (05.82).
    pub needs: Option<Needs>,
}

impl Setup {
    /// Its action `id`.
    pub fn action(&self, id: &ActionId) -> Option<&SetupAction> {
        self.actions.iter().find(|a| a.id.as_ref() == Some(id))
    }

    /// The tools its actions add or run (`add`, `operation`): their spans bound it (06.158).
    pub fn tools(&self) -> Vec<&ToolId> {
        self.actions
            .iter()
            .filter_map(|a| match &a.step {
                SetupStep::AddTool(t) | SetupStep::Operation { tool: t, .. } => Some(t),
                _ => None,
            })
            .collect()
    }
}

/// The dependencies a setup needs (05.82): the project adds them its own way and installs them; the setup waits
/// until it declares them.
#[derive(Debug, Clone)]
pub struct Needs {
    /// Their ecosystem: where `add: {tool}` takes the tool's package from.
    pub ecosystem: crate::ids::EcosystemId,
    /// What they are to the project.
    pub role: NeedRole,
}

/// What a setup's packages are to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum NeedRole {
    /// Test dependencies.
    Test,
    /// Development dependencies.
    Dev,
}

impl NeedRole {
    /// How the waiting note names them: `test dependencies`.
    pub fn words(self) -> &'static str {
        match self {
            NeedRole::Test => "test dependencies",
            NeedRole::Dev => "development dependencies",
        }
    }
}

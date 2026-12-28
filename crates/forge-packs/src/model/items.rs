//! Packs and the items they hold that the plan decides: rules, policies, capabilities, setups (spec 02, 04, 05).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use forge_core::keypath::Segments;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::hook::Saved;
use crate::ids::{
    ActionId, CapabilityId, CatalogueId, DataName, EcosystemId, LanguageId, OpName, PackId, RuleId, SetupId, ToolId,
};
use crate::model::Provenance;
use crate::model::ast::AstRule;
use crate::model::code::{Builtin, BuiltinRef, CodeRef, Reads, kind};
use crate::model::condition::{Condition, Plan, Run};
use crate::model::ecosystem::Language;
use crate::model::file_set::{EntryFiles, RelatedRule};
use crate::model::file_test::FileTest;
use crate::model::files::FilesCheck;
use crate::model::grep::Grep;
use crate::model::guard::Judges;
use crate::model::package::PackageOf;
use crate::model::settings::Settings;
use crate::model::setup::{ActionHole, AddLines, SetValues, WhyHole};
use crate::model::shell::Script;
use crate::model::support::InEach;
use crate::model::values::FilePatterns;
use forge_core::duration;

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
    /// The scratch directory's files too (`outside_repository: true`).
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
    /// What a file holds.
    pub holds: FileTest,
    /// Whether scratch files count.
    pub scratch: Scratch,
    /// Only the files no formatter rule active in the unit judges (`unformatted: true`, 04.132).
    pub unformatted: bool,
}

/// What a pattern whose matches are counted asks of their number (04.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Ratchet {
    /// It does not grow.
    NoIncrease,
    /// It does not shrink.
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

/// An `ast-grep` enforcement: a structural pattern, compiled for its language at load (04.22).
#[derive(Debug, Clone)]
pub struct AstGrep {
    /// The files it is about.
    pub of: EntryFiles,
    /// Its message; absent: the rule's description.
    pub says: Option<String>,
    /// What it asks of the number of matches; `None`: that there is none.
    pub mode: Option<Ratchet>,
    /// What it matches, and what replaces a match.
    pub rule: AstRule,
    /// Whether it replaces its matches where fixes are applied (`fix`).
    pub fixes: bool,
    /// Type tests by metavariable.
    pub where_: Vec<(String, TypeTest)>,
    /// The packages that give those types, each installed for it to judge.
    pub typed_by: Vec<PackageOf>,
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
        /// Its arguments (06.39).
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

/// An action, and how it runs.
#[derive(Debug, Clone)]
pub struct Runs {
    /// What runs.
    pub action: Action,
    /// Where the rule has it run, once in each; `None`: as the operation it is says.
    pub in_each: Option<InEach>,
    /// Its own time limit; `None`: the run policy's.
    pub timeout: Option<Duration>,
}

impl Runs {
    /// `action`, run as it says itself.
    pub(crate) fn of(action: Action) -> Runs {
        Runs { action, in_each: None, timeout: None }
    }

    /// What it runs once in each of: as the rule says, else its operation, as its tool in `catalog` declares it.
    pub fn in_each<'x>(&'x self, catalog: &'x crate::Catalog) -> Option<&'x InEach> {
        let of_operation = || match &self.action {
            Action::Tool { tool, op, .. } => catalog.tool(tool)?.operations.get(op)?.runs_in_each(),
            _ => None,
        };
        self.in_each.as_ref().or_else(of_operation)
    }

    /// Whether it is given the rule's files where it is given no others (06.71): it reads files and its own arguments
    /// name none.
    pub fn takes_the_rules_files(&self, catalog: &crate::Catalog) -> bool {
        match &self.action {
            Action::Tool { tool, op, args, .. } => {
                let op = catalog.tool(tool).and_then(|t| t.operations.get(op));
                op.is_some_and(|op| op.reads_the_rules_files(args))
            }
            Action::Shell(script) => {
                script.takes_files() || matches!(self.in_each, Some(InEach::File | InEach::Directory))
            }
            Action::Function { .. } | Action::Extension { .. } => false,
        }
    }
}

/// A `run`, `shell` or `format` enforcement.
#[derive(Debug, Clone)]
pub struct RunCheck {
    /// The files it is about.
    pub of: EntryFiles,
    /// The message of a finding without one; `None`: the rule's description.
    pub says: Option<String>,
    /// Its phase.
    pub phase: Phase,
    /// What runs on the whole project.
    pub whole: Runs,
    /// What runs on the changed files, if it can.
    pub on_files: Option<Runs>,
    /// The data whose `related` entry says which files a changed one stands for in `on_files`, and its rules (04.129).
    pub files_via: Option<(DataName, Vec<RelatedRule>)>,
    /// The files outside the scope whose change makes it due, whole (04.76).
    pub when_changed: FilePatterns,
    /// The formatter it is (`format`), whose operations it runs.
    pub formats: Option<ToolId>,
}

impl RunCheck {
    /// What runs on the changed files: `on_files`, else the whole action.
    pub fn files_action(&self) -> &Runs {
        self.on_files.as_ref().unwrap_or(&self.whole)
    }

    /// Its actions: the whole action, then that of `on_files`.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        std::iter::once(&self.whole).chain(&self.on_files).map(|runs| &runs.action)
    }
}

/// One enforcement of a rule.
#[derive(Debug, Clone, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum Enforcement {
    /// `ast-grep`.
    AstGrep(Box<AstGrep>),
    /// `grep`.
    Grep(Box<Grep>),
    /// `tool`.
    Tool(ToolCheck),
    /// `check`.
    #[strum(serialize = "check")]
    Settings(Box<Settings>),
    /// `files`.
    Files(Box<FilesCheck>),
    /// `run`.
    Run(Box<RunCheck>),
}

/// The tools whose type service `enforcements`, of a rule of `scope`, need (06.126, 06.155): its language's type-service
/// tool when one of them asks a code question (an `ast-grep` `where`) or a `typecheck` run of a language a type-service
/// tool serves, then each tool one of them calls an operation of that a server serves.
pub fn type_tools<'e>(
    scope: Option<&'e Language>,
    enforcements: &[&'e Enforcement],
    catalog: &'e crate::Catalog,
) -> Vec<&'e ToolId> {
    let asked = enforcements.iter().filter_map(|e| {
        let own = e.of().and_then(|of| catalog.ecosystems().languages.get(of.language.as_ref()?));
        own.or(scope).and_then(|l| l.types.as_ref()).filter(|_| e.asks_types())
    });
    let mut out: Vec<&ToolId> = Vec::new();
    for tool in asked.chain(enforcements.iter().flat_map(|e| e.served_tools(catalog))) {
        if !out.contains(&tool) {
            out.push(tool);
        }
    }
    out
}

impl Enforcement {
    /// Whether it compares the change with its base, so that it does not apply where there is no base (04
    /// Definitions, 08.28): a ratchet pattern (`no-increase`, `no-decrease`), a `check` whose every entry is a `never`,
    /// a `files` pair or immutable, a `run` whose function reads only the change; and whatever is asked only of files the
    /// change made something of.
    pub fn compares_with_base(&self) -> bool {
        (match self {
            Enforcement::Grep(g) => g.mode.is_some(),
            Enforcement::AstGrep(a) => a.mode.is_some(),
            Enforcement::Settings(s) => s.compares_with_base(),
            Enforcement::Files(f) => f.compares_with_base(),
            Enforcement::Run(r) => r.whole.action.reads_a_change(),
            Enforcement::Tool(_) => false,
        }) || self.of().is_some_and(|of| !of.set.change.is_empty())
    }

    /// Its name as written (`ast-grep`, `grep`, `tool`, `check`, `files`, `run`).
    pub fn kind(&self) -> &'static str {
        self.into()
    }

    /// The step of a check run its jobs belong to (08.19); `None` for a `tool` enforcement, which runs nothing by
    /// itself.
    pub fn step(&self) -> Option<Step> {
        let pattern = |mode: Option<Ratchet>| if mode.is_some() { Step::Ratchets } else { Step::Patterns };
        match self {
            Enforcement::Grep(g) => Some(pattern(g.mode)),
            Enforcement::AstGrep(a) => Some(pattern(a.mode)),
            Enforcement::Run(r) => Some(Step::Phase(r.phase)),
            Enforcement::Files(f) => Some(Step::Phase(f.phase)),
            Enforcement::Settings(_) => Some(Step::Ratchets),
            Enforcement::Tool(_) => None,
        }
    }

    /// The files it is about, of those of the rule's scope; `None`: a tool's codes, which are switched on for the scope.
    pub fn of(&self) -> Option<&EntryFiles> {
        match self {
            Enforcement::AstGrep(a) => Some(&a.of),
            Enforcement::Grep(g) => Some(&g.of),
            Enforcement::Settings(s) => Some(&s.of),
            Enforcement::Files(f) => Some(&f.of),
            Enforcement::Run(r) => Some(&r.of),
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

    /// A `check` of settings.
    pub fn settings(&self) -> Option<&Settings> {
        match self {
            Enforcement::Settings(s) => Some(s),
            _ => None,
        }
    }

    /// Whether it is a `run` of this phase.
    pub fn runs_phase(&self, phase: Phase) -> bool {
        self.run().is_some_and(|r| r.phase == phase)
    }

    /// The actions it runs: a run's (the whole action, `on_files`); none for the others.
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

    /// Whether it asks the type service of its language, where one serves it (06.126): an `ast-grep` `where`, or a
    /// `typecheck` run.
    fn asks_types(&self) -> bool {
        match self {
            Enforcement::AstGrep(a) => !a.where_.is_empty(),
            Enforcement::Run(r) => r.phase == Phase::Typecheck,
            Enforcement::Grep(_) | Enforcement::Tool(_) | Enforcement::Settings(_) | Enforcement::Files(_) => false,
        }
    }

    /// Whether it judges only as a stand-in for a `tool` enforcement in effect (`stand_in: true`, 04.42).
    pub fn stand_in(&self) -> bool {
        matches!(self, Enforcement::AstGrep(a) if a.stand_in)
    }

    /// What it compares against, when it says (`files`).
    pub fn base(&self) -> Option<BaseRef> {
        match self {
            Enforcement::Files(f) => Some(f.base),
            _ => None,
        }
    }

    /// Whether it reads its unit's data: `settings`, `files`, or a run whose `files_via` maps through data.
    pub fn reads_unit_data(&self) -> bool {
        matches!(self, Enforcement::Settings(_) | Enforcement::Files(_))
            || self.run().is_some_and(|r| r.files_via.is_some())
    }
}

/// A step of a check run (08.19): ratchets, patterns, then each phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    /// Every pattern that counts its matches.
    Ratchets,
    /// Every other pattern.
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
    pub apply: Runs,
    /// Its result is the rule's lint result after an edit: its operation has `findings`, and the rule's lint on files is
    /// the same tool's (04.81).
    pub reports: bool,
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
        /// Those git marks executable.
        executable: Executable,
    },
}

/// The files of a test case that git marks executable.
#[derive(Debug, Clone, Default)]
pub struct Executable {
    /// Of those committed first.
    pub head: BTreeSet<String>,
    /// Of those written over them.
    pub files: BTreeSet<String>,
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
    /// The packages declared for the cases, each at one version.
    pub deps: Vec<PackageOf>,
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
        enforced.chain(self.fix.iter().flat_map(|f| f.apply.action.tools()))
    }

    /// Every tool it runs or is about: those it runs, and its `tools` (06.158).
    pub fn all_tools(&self) -> impl Iterator<Item = &ToolId> {
        self.tools_run().chain(&self.tools)
    }

    /// Every action it runs: its `run` enforcements' and its fix's.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.enforce.iter().flat_map(Enforcement::actions).chain(self.fix.iter().map(|f| &f.apply.action))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Policies

/// A sandbox setting.
#[derive(Debug, Clone)]
pub struct SandboxEntry {
    /// The key path under Claude Code's `sandbox` settings.
    pub key: forge_core::keypath::Segments,
    /// The value.
    pub value: Value,
}

/// A policy test case (04.126): a call; a command run among files; calls in order.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PolicyCase {
    /// A command, or another tool's call: `Read(.env)`, `Grep({"pattern": "x"})`.
    Text(String),
    /// A command run in a directory holding files.
    Command(CommandCase),
    /// Calls in order.
    Calls(CallsCase),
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

/// Calls in order, the last one judged.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallsCase {
    /// Each call as a case alone is written, or the time that passes before the next one (`31s`).
    #[schemars(length(min = 1))]
    pub calls: Vec<CallsStep>,
}

/// One step of a list of calls.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(from = "String")]
#[schemars(with = "String", inline, description = "")]
pub enum CallsStep {
    /// A call.
    Call(String),
    /// Seconds that pass.
    Pause(u64),
}

impl From<String> for CallsStep {
    fn from(text: String) -> CallsStep {
        duration::parse(&text).map_or(CallsStep::Call(text), |d| CallsStep::Pause(d.as_secs()))
    }
}

impl std::fmt::Display for CallsStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallsStep::Call(call) => f.write_str(call),
            CallsStep::Pause(seconds) => write!(f, "{seconds}s"),
        }
    }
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
            PolicyCase::Calls(c) => {
                f.write_str(&c.calls.iter().map(CallsStep::to_string).collect::<Vec<_>>().join("; "))
            }
        }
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

/// One test case of a catalogue (05.106).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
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
    /// What one entry is: `$NAME` names it.
    pub entry: AstRule,
    /// Which entries a path lists.
    pub reach: Reach,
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
    /// `set`: values a config file lacks.
    Set(SetValues),
    /// `lines`: lines a text file lacks.
    Lines(AddLines),
    /// `add: <tool>`: its package, a dependency the project adds (05.83).
    AddTool(ToolId),
    /// `add: <ecosystem>:<name>`: a dependency the project adds (05.83).
    AddPackage(PackageOf),
    /// `create`: a file, whose text is beside `setup.yaml` at the same path (05.85).
    Create(String),
    /// `run: <tool>/<operation>`.
    Operation {
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
    },
    /// `delete`: deletes a file.
    Delete(String),
    /// `run: forge/<name>`: a `setup-action` extension.
    Extension {
        /// The extension.
        code: CodeRef<kind::SetupAction>,
        /// What it is given (`with`).
        value: Value,
    },
}

impl SetupStep {
    /// The values it sets in a file, when that is what it does.
    pub fn set(&self) -> Option<&SetValues> {
        match self {
            SetupStep::Set(set) => Some(set),
            _ => None,
        }
    }
}

/// One action of a setup.
#[derive(Debug, Clone)]
pub struct SetupAction {
    /// Its id, if later actions or `settings` enforcements name it.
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
    /// How the question names it.
    pub label: String,
    /// Its place among the setups asked, the lowest first.
    pub rank: i64,
    /// Where it applies (may name rules; its run atoms are judged on this machine when it is proposed).
    pub when: Condition<Run>,
    /// Why it is offered.
    pub why: Option<Template<WhyHole>>,
    /// Its actions, never empty.
    pub actions: Vec<SetupAction>,
    /// The texts beside its `setup.yaml`, by path relative to its directory.
    pub templates: BTreeMap<String, String>,
    /// Items it replaces.
    pub replaces: Vec<SetupId>,
    /// The dependencies its packages are added to (05.82).
    pub adds_to: Option<AddsTo>,
}

impl Setup {
    /// Its action `id`.
    pub fn action(&self, id: &ActionId) -> Option<&SetupAction> {
        self.actions.iter().find(|a| a.id.as_ref() == Some(id))
    }

    /// The tools its actions add or run (`add`, `run`): their spans bound it (06.158).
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

/// The dependencies a setup's packages are added to (05.82), `{pypi: test}`: the project adds them its own way and
/// installs them; the setup waits until it declares them.
#[derive(Debug, Clone)]
pub struct AddsTo {
    /// Their ecosystem: where `add: <tool>` takes the tool's package from.
    pub ecosystem: EcosystemId,
    /// What they are to the project.
    pub role: DependencyRole,
}

/// What a setup's packages are to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DependencyRole {
    /// Test dependencies.
    Test,
    /// Development dependencies.
    Dev,
}

impl DependencyRole {
    /// How the waiting note names them: `test dependencies`.
    pub fn words(self) -> &'static str {
        match self {
            DependencyRole::Test => "test dependencies",
            DependencyRole::Dev => "development dependencies",
        }
    }
}

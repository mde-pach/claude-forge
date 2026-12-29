//! What items stand on: file roles (spec 03), tools (spec 06), command models (spec 06, read by the guard), and
//! pack data (spec 02).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use forge_core::glob::{Dialect, Glob, GlobTemplate};
use forge_core::holes;
use forge_core::keypath::Segments;
use forge_core::template::Template;
use forge_core::version::Version;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::fields::{TrueOr, told_apart, true_or};
use crate::hook::Saved;
use crate::ids::{CommandId, OpName, RoleName, ToolId};
use crate::model::Provenance;
use crate::model::condition::{Condition, Run};
use crate::model::package::PackageOf;
use crate::model::tool_audit::Audit;
use crate::model::tool_config::{CodeAt, Config, Location};
use crate::model::tool_findings::{Copies, Findings, FindingsOf, NotReady, Prepared};
use crate::model::tool_ops::{SelectHole, ValueHole, Word};
use crate::model::tool_pin::{Installer, Pin};
use crate::model::tool_release::{ByRelease, Codes, Guide, Releases};
use crate::model::tool_serve::{LanguageServer, Mcp};
use crate::model::tool_version::VersionRead;
use crate::model::values::{Globs, Pattern, file_or_folder};

// ---------------------------------------------------------------------------------------------------------------
// Roles

/// What a role's files are, for the engine (spec 03 `roles/<name>.yaml`, 03.51).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(transform = crate::wire::words)]
pub enum RoleMarker {
    /// Vendored code.
    Vendored,
    /// Excluded from every check.
    Excluded,
    /// Tests.
    Tests,
    /// Prose.
    Prose,
    /// A tool's cache.
    ToolCache,
    /// A type environment.
    TypeEnvironment,
    /// Packaging.
    Packaging,
    /// Lock files: every package manager's `locks` are files of it too, at any depth.
    Locks,
}

/// A named set of repository files (spec 03).
#[derive(Debug, Clone)]
pub struct Role {
    /// Its name.
    pub name: RoleName,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what the files are.
    pub description: String,
    /// The default patterns, relative to the unit holding the file (03.62).
    pub files: Globs,
    /// Patterns read from tools' configuration.
    pub config: Vec<crate::model::role_config::Part>,
    /// The umbrella roles that include it, resolved and acyclic.
    pub part_of: Vec<RoleName>,
    /// Its markers.
    pub markers: BTreeSet<RoleMarker>,
}

// ---------------------------------------------------------------------------------------------------------------
// Tools

/// What the name of a value of the unit's environment starts with, in a template (03.69).
pub(crate) const ENVIRONMENT_VALUE: &str = "environment.";

/// The placeholder of the person's configuration directory, in what the search for an environment is kept by (03.68).
pub const CONFIG_DIR: &str = "config_dir";

/// What a probe says of an environment (03.69): each a list of items.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    strum::Display,
    strum::EnumString,
    strum::VariantArray,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum EnvironmentValue {
    /// Its interpreter.
    Interpreter,
    /// The directories its packages are in.
    Packages,
    /// Its interpreter's version, `<major>.<minor>`.
    Version,
}

impl EnvironmentValue {
    /// The name a template gives it: `environment.interpreter`.
    pub fn name(self) -> String {
        format!("{ENVIRONMENT_VALUE}{self}")
    }
}

/// Where a tool's executable comes from (spec 06 `source`), tried in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The project's environments.
    Project,
    /// Forge's pin (`pin`).
    Pinned,
    /// The search path.
    Path,
}

/// What a program is asked: the lines it prints, kept until what they depend on changes (06.151, 03.68).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The operation asked, `<tool>/<operation>`, or the words of a command.
    pub run: AskedRun,
    /// What makes the answer old when it changes: files (globs), `$VARIABLE`, every variable of a prefix (`$POETRY_*`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub kept_by: Vec<AskedKeep>,
}

/// Who is asked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(untagged)]
pub enum AskedRun {
    /// An operation of a tool.
    Operation(#[schemars(with = "String")] OperationOf),
    /// The words of a command, its program first.
    Command(#[schemars(length(min = 1))] Vec<String>),
}

told_apart!(AskedRun { serde_json::Value::is_array => AskedRun::Command; AskedRun::Operation });

/// One thing an answer depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskedKeep {
    /// The files a glob matches: of the unit or a directory above it, of the person's home (`~/…`), or absolute.
    Files(GlobTemplate<ValueHole>),
    /// A variable's value.
    Variable(String),
    /// Every variable whose name starts so.
    Variables(String),
}

impl fmt::Display for AskedKeep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AskedKeep::Files(glob) => glob.fmt(f),
            AskedKeep::Variable(name) => write!(f, "${name}"),
            AskedKeep::Variables(prefix) => write!(f, "${prefix}*"),
        }
    }
}

impl serde::Serialize for AskedKeep {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for AskedKeep {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<AskedKeep, D::Error> {
        let text = String::deserialize(d)?;
        let read = match (text.starts_with('$'), text.strip_suffix('*')) {
            (true, Some(prefix)) => variable(prefix).map(AskedKeep::Variables),
            (true, None) => variable(&text).map(AskedKeep::Variable),
            (false, _) => GlobTemplate::parse(&text, Dialect::Files).map(AskedKeep::Files).map_err(|e| e.to_string()),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// The name of the variable `written` names: `$NAME`.
pub(crate) fn variable(written: &str) -> Result<String, String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let named = |name: &&str| name.starts_with(|c| word(c) && !c.is_ascii_digit()) && name.chars().all(word);
    let name = written.strip_prefix('$').filter(named);
    name.map(str::to_owned).ok_or_else(|| format!("{written} is no variable: $NAME, as $VIRTUAL_ENV"))
}

/// An operation of a tool, written `<tool>/<operation>`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct OperationOf {
    /// The tool.
    pub tool: ToolId,
    /// Its operation.
    pub op: OpName,
}

impl TryFrom<String> for OperationOf {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, read at load")]
    fn try_from(text: String) -> Result<OperationOf, String> {
        let (tool, op) = text.split_once('/').ok_or_else(|| format!("{text:?} is not <tool>/<operation>"))?;
        let tool = ToolId::parse(tool).map_err(|e| e.to_string())?;
        Ok(OperationOf { tool, op: OpName::parse(op).map_err(|e| e.to_string())? })
    }
}

impl From<OperationOf> for String {
    fn from(OperationOf { tool, op }: OperationOf) -> String {
        format!("{tool}/{op}")
    }
}

/// A tool that runs instead where its condition holds (spec 06.26).
#[derive(Debug, Clone)]
pub struct Substitute {
    /// The tool that runs.
    pub tool: ToolId,
    /// Where it does.
    pub when: Condition<Run>,
}

/// A declared operation (spec 06 `operations`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// Its words, by release; what they name is what a caller gives it (`{1}`…, `{file}`, `{files}`, `{args}`). Left
    /// out where only its server can answer (`served`).
    #[serde(default)]
    #[schemars(with = "Option<ByRelease<Vec<Word>>>")]
    pub args: ByRelease<Vec<Word>>,
    /// Which of `programs` it runs (06.172); left out, the one the tool was found by.
    pub program: Option<String>,
    /// The words added to it for the rules that switch codes on, `{codes}` being all their codes with commas between:
    /// `[--only, "{codes}"]`. They share this run, which is always the command, never the server; what the project's
    /// own configuration selects is another run (06.173).
    #[serde(default)]
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub select: Vec<Template<SelectHole>>,
    /// It reads a file on its standard input, `{file}` being its path; `formats: stdin` says so already.
    #[serde(default, deserialize_with = "crate::fields::marker")]
    #[schemars(with = "Option<crate::fields::True>")]
    pub(crate) stdin: bool,
    /// Its part when a rule says `format: <tool>` (06.148).
    pub formats: Option<Formats>,
    /// The tool's running language server answers it instead of a new run (06.155). When it does not, the command of
    /// `args` runs; without `args`, the run says that it could not check.
    pub served: Option<Served>,
    /// The files it reads among those it is given, by name: `*.tf`; left out, all (06.71).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub reads: Vec<Glob>,
    /// It runs once in each of these; left out, once.
    pub in_each: Option<InEach>,
    /// The files Forge writes for the run, by their name in `{scratch}`.
    #[serde(default)]
    pub prepares: BTreeMap<String, Prepared>,
    /// It runs on Forge's copies of its files (`true`), and what they hide.
    #[serde(default, deserialize_with = "true_or")]
    #[schemars(with = "Option<TrueOr<Copies>>")]
    pub copies: Option<Copies>,
    /// Output that says the machine or the project is not ready for it.
    #[serde(default)]
    pub not_ready: Vec<NotReady>,
    /// How its output becomes findings (06.75); without it, its exit status alone says whether it passed, or pack code
    /// is given its output (06.51).
    #[serde(skip)]
    pub findings: Option<Arc<Findings>>,
    /// The same, as the file writes it.
    #[serde(rename = "findings")]
    pub(crate) findings_of: Option<FindingsOf>,
    /// The form of a line naming a code it fixed (its group `code`, 06.81).
    pub(crate) fixed: Option<Pattern>,
}

/// The part of an operation that formats (06.148).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum Formats {
    /// It checks the files.
    Check,
    /// It writes them.
    Write,
    /// It reads one on its standard input and prints it formatted.
    Stdin,
}

/// Where an operation runs, once in each.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline)]
pub enum InEach {
    /// Each file it is given.
    File,
    /// Each directory of them.
    Directory,
    /// Each directory that holds this file or folder (`go.mod`, `app/`): the tool checks one project a run, the one
    /// it runs in, and never enters another below (06.168).
    Holding(String),
}

impl TryFrom<String> for InEach {
    type Error = String;

    fn try_from(text: String) -> Result<InEach, String> {
        let meant = |word: &str| word.starts_with(text.trim_end_matches("ies").trim_end_matches('s'));
        match text.as_str() {
            "file" => Ok(InEach::File),
            "directory" => Ok(InEach::Directory),
            _ => match ["file", "directory"].into_iter().find(|word| meant(word)) {
                Some(word) => Err(format!("{text} names no file or folder: write `{word}` to run once in each")),
                None => file_or_folder(text).map(InEach::Holding),
            },
        }
    }
}

impl Operation {
    /// Whether it reads a file on its standard input; never read as a usage error (06.48).
    pub fn reads_stdin(&self) -> bool {
        self.stdin || self.formats == Some(Formats::Stdin)
    }

    /// Whether a run of it is told the codes of the rules that ask it, by its command line or a file it `prepares`:
    /// what it then finds is theirs (06.173).
    pub fn is_told_codes(&self) -> bool {
        !self.select.is_empty() || self.prepares.values().any(Prepared::names_a_code)
    }

    /// What it runs once in each of: a file where it takes one.
    pub fn runs_in_each(&self) -> Option<&InEach> {
        self.in_each.as_ref().or_else(|| self.takes_a_file().then_some(&InEach::File))
    }

    /// What its words name.
    fn names(&self) -> impl Iterator<Item = Cow<'_, str>> {
        self.args.values().flatten().flat_map(Word::names)
    }

    /// How many arguments a call fills `{1}`…`{N}` with.
    pub fn params(&self) -> usize {
        self.names().filter_map(|n| n.parse().ok()).max().unwrap_or(0)
    }

    /// Whether a call may have more arguments (`{args}`).
    pub(crate) fn takes_more(&self) -> bool {
        self.names().any(|n| n == "args")
    }

    /// Whether it takes one file (`{file}`).
    pub fn takes_a_file(&self) -> bool {
        self.names().any(|n| n == "file")
    }

    /// Whether it reads files: those it is given, else the rule's (06.71).
    pub fn reads_files(&self) -> bool {
        self.takes_files() || self.copies.is_some() || self.in_each == Some(InEach::Directory)
    }

    /// Whether a call with `args` is given the rule's files: it reads files and its own arguments name none (06.71).
    pub fn reads_the_rules_files(&self, args: &[String]) -> bool {
        self.reads_files() && args.len() <= self.params()
    }

    /// The codes `output` says it fixed (06.81), each once.
    pub fn fixed(&self, output: &str) -> BTreeSet<String> {
        let codes = output.lines().filter_map(|line| self.fixed.as_ref()?.named(line, "code"));
        codes.map(str::to_owned).collect()
    }

    /// Whether it takes files: its words name them (`{file}`, `{files}`), or its server is asked each and nothing else
    /// lists them (06.155).
    pub fn takes_files(&self) -> bool {
        let asked_each = self.served.as_ref().is_some_and(|s| s.method.per_file() && s.listed_by.is_none());
        asked_each || self.names().any(|n| n == "file" || n == "files")
    }
}

/// How a server of the tool answers an operation (06.155): what it is asked; each diagnostic it gives is read by the
/// operation's `findings`, as one of its command line's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// The request, by its name in the language server protocol.
    pub method: ServedAsk,
    /// The operation of this tool that lists the files of a whole run (from its directory, or absolute), for a server
    /// asked file by file; left out, they are the files of the rule's scope.
    #[schemars(with = "Option<String>")]
    pub listed_by: Option<OpName>,
}

/// What a server is asked for an operation (06.155): an LSP method, whose answer the protocol defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, JsonSchema)]
#[schemars(transform = crate::wire::words)]
pub enum ServedAsk {
    /// Every file's diagnostics: an operation over the whole project, given no files.
    #[serde(rename = "workspace/diagnostic")]
    WorkspaceDiagnostic,
    /// Each file's diagnostics, the file shown as on disk: those it answers with, or, of a server that is not asked
    /// them, those it announces by itself. No file is called clean while the server says that it works.
    #[serde(rename = "textDocument/diagnostic")]
    DocumentDiagnostic,
    /// Each file's text as the server formats it.
    #[serde(rename = "textDocument/formatting")]
    Formatting,
}

impl ServedAsk {
    /// Whether it asks file by file.
    pub fn per_file(self) -> bool {
        self != ServedAsk::WorkspaceDiagnostic
    }
}

/// How the tool says that its command line is wrong (06.47).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// The exit statuses it ends with.
    #[schemars(length(min = 1))]
    pub exit: Vec<i32>,
    /// What it says then, looked for in its whole output, standard output first.
    #[serde(deserialize_with = "crate::fields::of_text")]
    pub matches: Pattern,
}

/// Why a run failed, as its output says (06.73): the lines `errors` matches, of standard error first, else the last
/// lines of standard error, then those of standard output.
pub fn failure(errors: Option<&Pattern>, stdout: &str, stderr: &str) -> String {
    let declared = errors.map(|errors| move |line: &str| errors.is_match(line));
    forge_core::failure::reason(stderr, stdout, declared.as_ref().map(|f| f as &dyn Fn(&str) -> bool))
}

holes! {
    /// What a tool's variable names.
    pub EnvHole in program {
        /// The folder on this machine of the MCP server it is (06.138).
        Home,
    }
}

/// A tool (spec 06).
#[derive(Debug, Clone)]
pub struct Tool {
    /// Its id.
    pub id: ToolId,
    /// Where it was read.
    pub provenance: Provenance,
    /// One line: what it does.
    pub description: String,
    /// How notes name it: its label, the id when absent.
    pub label: String,
    /// Its sources, in order, never empty.
    pub sources: Vec<Source>,
    /// The names of its executable, in the order they are looked for.
    pub programs: Vec<String>,
    /// Those that are files of the repository, looked for from the unit up (`./gradlew`, 06.171).
    pub in_repository: Vec<String>,
    /// The tools that can run it (`node`), any when empty: no environment that runs on another launches it (06.21).
    pub runs_on: Vec<ToolId>,
    /// The packages that provide it: the project's is the first it has, Forge's the first.
    pub packages: Vec<PackageOf>,
    /// Its substitutes, in order.
    pub substitutes: Vec<Substitute>,
    /// How its version is read.
    pub version: VersionRead,
    /// The releases its file covers; `None`: Forge does not drive it.
    pub releases: Option<Releases>,
    /// Its operations.
    pub operations: BTreeMap<OpName, Operation>,
    /// How it says that its command line is wrong; `None`: no output of it says so.
    pub usage: Option<Usage>,
    /// The lines of its output that say why it failed (`errors`, 06.73).
    pub errors: Option<Pattern>,
    /// The variables every invocation is launched with, `None` taking one away (`env`, 06.44).
    pub env: BTreeMap<String, Option<Template<EnvHole>>>,
    /// Its diagnostic codes.
    pub codes: Codes,
    /// Where the project configures it and how Forge's settings reach it; `None`: configured wherever it runs
    /// (06.58). The newest release's, where it changes between releases.
    pub config: Option<Config>,
    /// Its config, by release (06.159).
    pub(crate) configs: ByRelease<Config>,
    /// Its audit; `None`: not auditable.
    pub audit: Option<Audit>,
    /// Forge's pin, if any (bundled tools only).
    pub pin: Option<Pin>,
    /// How it installs packages, when it does (bundled tools only).
    pub installer: Option<Installer>,
    /// Its language server, which the type service runs (bundled tools only).
    pub language_server: Option<LanguageServer>,
    /// The MCP server it is (bundled tools only).
    pub mcp: Option<Mcp>,
    /// Values its words name, by name: each what the first program asked that answers prints (06.151).
    pub values: BTreeMap<String, Vec<Asked>>,
    /// The dependencies (a language) it requires, each with its versions (`requires`, 06.158).
    pub requires: Vec<PackageOf>,
    /// The tool Forge prefers to it for the same job (05.107).
    pub(crate) preferred: Vec<(ToolId, Guide)>,
}

impl Tool {
    /// Why a run of it failed, as its output says (06.73).
    pub fn failure(&self, stdout: &str, stderr: &str) -> String {
        failure(self.errors.as_ref(), stdout, stderr)
    }

    /// The operation that is this part of formatting (`formats`, 06.148).
    pub fn formats(&self, part: Formats) -> Option<&OpName> {
        self.operations.iter().find(|(_, op)| op.formats == Some(part)).map(|(name, _)| name)
    }

    /// Whether a rule switches its codes on on its command line (`select`), not in its configuration (06.173).
    pub fn selects(&self) -> bool {
        self.operations.values().any(|op| !op.select.is_empty())
    }

    /// What says whether its configuration switches a rule's codes on: nothing, when they are on its command line.
    pub fn audited_by(&self) -> Option<&Audit> {
        self.audit.as_ref().filter(|_| !self.selects())
    }

    /// Whether a running server answers its operation `op` (06.155).
    pub fn is_served(&self, op: &str) -> bool {
        self.operations.get(op).is_some_and(|o| o.served.is_some())
    }

    /// Whether its templates name a value of its unit as `name` (06.150): its environment's, or one of its `values`.
    pub fn is_value(&self, name: &str) -> bool {
        name.starts_with(ENVIRONMENT_VALUE) || self.values.contains_key(name)
    }

    /// Whether a word of its templates depends on what the project's configuration sets (06.176).
    pub fn asks_settings(&self) -> bool {
        self.words().any(|word| matches!(word, Word::Unset { .. }))
    }

    /// The names of the project's files its templates give in place of Forge's (06.178).
    pub fn asks_files(&self) -> impl Iterator<Item = &String> {
        self.words().flat_map(|word| if let Word::Theirs { names, .. } = word { names.as_slice() } else { &[] })
    }

    fn words(&self) -> impl Iterator<Item = &Word> {
        self.operations.values().flat_map(|op| op.args.values()).flatten()
    }

    /// What its message says of a module that is not installed (06.82).
    pub fn uninstalled(&self) -> Option<&Pattern> {
        self.operations.values().find_map(|o| o.findings.as_ref()?.uninstalled.as_ref())
    }

    /// Whether its file covers `release`.
    pub fn covers(&self, release: &Version) -> bool {
        self.releases.as_ref().is_some_and(|r| r.cover(release))
    }

    /// Its configs of older releases (06.159), each with whether the file covers those releases.
    fn older_configs(&self) -> impl Iterator<Item = (bool, &Config)> {
        let covers = self.releases.as_ref().map(|r| &r.covers);
        self.configs.changes().rev().skip(1).filter_map(move |(from, config)| Some((from >= covers, config?)))
    }

    /// The tool as `release` sees it (06.159): with that release's `config`; with its own for one the file does not
    /// cover, or when the release is not known.
    pub fn at_release(&self, release: Option<&Version>) -> Cow<'_, Tool> {
        let config = release.filter(|r| self.covers(r)).and_then(|r| self.configs.at(r));
        match config.filter(|c| self.config.as_ref() != Some(c)) {
            Some(config) => Cow::Owned(Tool { config: Some(config.clone()), ..self.clone() }),
            None => Cow::Borrowed(self),
        }
    }

    /// The tool as each release its file covers sees it (06.159), the newest first.
    pub fn at_each_release(&self) -> impl Iterator<Item = Cow<'_, Tool>> {
        let older = self.older_configs().filter(|(covered, _)| *covered);
        let older = older.map(|(_, c)| Cow::Owned(Tool { config: Some(c.clone()), ..self.clone() }));
        std::iter::once(Cow::Borrowed(self)).chain(older)
    }

    /// The config files of the releases before those its file covers (06.159).
    pub fn before(&self) -> impl Iterator<Item = &Location> {
        self.older_configs().filter(|(covered, _)| !covered).flat_map(|(_, c)| &c.files)
    }

    /// The oldest release its file covers.
    pub fn oldest(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.covers)
    }

    /// Whether a version its file does not cover is another program: the tool is not there (06.28).
    pub fn absent_when_not_covered(&self) -> bool {
        self.releases.as_ref().is_some_and(|r| r.not_covered.is_some())
    }

    /// The newest release the tool file has been proven on.
    pub fn tested(&self) -> Option<&Version> {
        self.releases.as_ref().map(|r| &r.tested)
    }

    /// Whether something its file says holds on some releases only: words, a config, a code.
    pub fn changes_by_release(&self) -> bool {
        self.operations.values().any(|o| o.args.changes().len() > 1)
            || self.configs.changes().len() > 1
            || !(self.codes.added.is_empty() && self.codes.renamed.is_empty())
    }

    /// Whether its sources take Forge's pin (a `pinned` entry, 06.24): the one answer to "is it pinned".
    pub fn is_pinned(&self) -> bool {
        self.pin.is_some() && self.sources.contains(&Source::Pinned)
    }

    /// The packages a project can have its own copy of the tool by (06.158): the version of the first it has says which
    /// release a unit runs. None where Forge never runs the project's copy (no `project` entry).
    pub fn projects_packages(&self) -> &[PackageOf] {
        if self.sources.contains(&Source::Project) { &self.packages } else { &[] }
    }

    /// Whether Forge drives it (it has `releases`), or only finds and reports it.
    pub fn is_driven(&self) -> bool {
        self.releases.is_some()
    }

    /// Its include setup (spec 05 "Include setup"): `<pack id of the tool>/tools/<tool>`, for a pack's tool whose
    /// tool file says how Forge writes in its config (06.61).
    pub fn include_setup(&self) -> Option<crate::ids::SetupId> {
        let pack = self.provenance.owner.pack()?;
        self.config.as_ref().filter(|c| c.is_written())?;
        crate::ids::SetupId::parse(&format!("{pack}/tools/{}", self.id)).ok()
    }

    /// Where its config says which codes it selects (06.167).
    pub fn selects_codes(&self) -> Option<&CodeAt> {
        self.code_at().iter().find(|c| !c.selected_by.is_empty())
    }

    /// The key paths, relative to the tool's settings, where codes are switched on or given options, or that replace
    /// those (`config.codes`), each cut before its first placeholder: `settings` never writes under one (04.46).
    pub(crate) fn code_keys(&self) -> Vec<Segments> {
        let mut out: Vec<Segments> = self.code_at().iter().flat_map(CodeAt::keys).collect();
        out.sort();
        out.dedup();
        out
    }

    /// `config.codes`: where its codes sit in its config.
    pub(crate) fn code_at(&self) -> &[CodeAt] {
        self.config.as_ref().map(|c| c.codes.as_slice()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Commands and data

/// A command model: what the guard knows about a command line beyond the shell (spec 06).
#[derive(Debug, Clone)]
pub struct CommandModel {
    /// Its id (the command name).
    pub id: CommandId,
    /// Where it was read.
    pub provenance: Provenance,
    /// The model; its ecosystem is checked to exist.
    pub(crate) model: Saved<crate::model::command::Command>,
}

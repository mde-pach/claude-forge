//! Command models (spec 06 Formats, `commands/<cmd>.yaml`): what the guard knows about a command beyond the shell
//! grammar — its options, its subcommands and what each does, the command it wraps or runs, the environment it
//! installs into, the manager that owns what it installs, the text it runs as a script.
//!
//! [`Command`] is the file's type and its schema. The file names the options of its `wrapper`, `shell` and `stdin`
//! beside their other fields and gives what else the command runs as `shell`, `interprets`, `nested` and
//! `wrapper.split`; the model holds one option vocabulary and one [`Runs`] list ([`CommandFile`] is the file's
//! shape, read into the model once).

use std::collections::BTreeMap;

use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::fields::{OneOrMany, True, marker, or_default};
use crate::ids::FactName;
use crate::model::holes::holes;
use crate::model::values::Pattern;

holes! {
    /// What a place a binary is installed in names.
    InstalledHole {
        /// The binary.
        Name,
    }
    /// What the initializer package of `@scope` names.
    ScopeHole {
        /// The scope, without its `@`.
        Scope,
    }
    /// What the initializer package of `@scope/name` names.
    ScopedHole {
        /// The scope, without its `@`.
        Scope,
        /// The name.
        Name,
    }
    /// What a manager's refusal names in its reason.
    OtherHole {
        /// The command that is not the manager.
        Other,
    }
    /// What a manager's refusal names in its detail.
    BypassHole {
        /// The command as typed, with its subcommand.
        Command,
        /// The command that is not the manager.
        Other,
    }
    /// What the refusal of packages declared in files names in its detail.
    DeclaredHole {
        /// The packages as the command names them, each in backquotes.
        Packages,
        /// The packages with a pinned version, each in backquotes.
        Pinned,
        /// The packages as words of a command line.
        Names,
    }
}

/// What a command or subcommand does (spec 06, `does`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::fields::words)]
pub enum Does {
    /// Installs packages into an environment (`pip install`).
    Install,
    /// Adds packages to the project's declared dependencies (`uv add`).
    Add,
    /// Installs the project's declared dependencies (`npm ci`).
    Sync,
    /// Changes the declared dependencies (`pnpm remove`).
    Change,
    /// Installs a tool for the person (`uv tool install`).
    ToolInstall,
    /// Creates a virtual environment.
    Venv,
    /// Runs the command after its options (a runner: `uv run`).
    Run,
    /// Runs a package's binary, fetching it unless it is installed (a launcher: `npx`).
    Exec,
    /// Runs a project initializer (`npm create`).
    Create,
    /// Only reads.
    Read,
}

impl Does {
    /// Whether it puts packages into an environment or the declared dependencies.
    pub fn installs(self) -> bool {
        matches!(self, Does::Install | Does::Add | Does::Sync | Does::Change | Does::ToolInstall)
    }

    /// Whether it launches a package (spec 04.112).
    pub fn launches(self) -> bool {
        matches!(self, Does::Exec | Does::Create)
    }
}

/// An option class (spec 06 Formats, "Option classes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OptionClass {
    /// Takes the next word, nothing more.
    Value,
    /// Takes a directory the command runs in.
    Dir,
    /// Takes a requirements file.
    Requirements,
    /// Takes an extra package.
    With,
    /// Takes the interpreter of the environment it installs into.
    Interpreter,
    /// Takes the package a launcher fetches.
    Package,
    /// Takes the module a runner runs.
    Module,
    /// Takes a file listing paths.
    FilesFrom,
    /// Takes a file the command writes.
    Output,
    /// Installs a local package in place.
    Editable,
    /// Aims the command at another environment than the project's.
    Elsewhere,
    /// Makes the command do nothing.
    DryRun,
    /// Gives the program inline.
    Program,
    /// Makes a reading command write.
    Writes,
    /// Takes the lock as it is.
    Locked,
    /// Takes a command line to run (a `shell`'s `script`: `sh -c`).
    Script,
    /// Takes a command line to run, with the words after it (a `wrapper`'s `split`: `env -S`).
    Split,
    /// Makes a wrapper only look a name up (a `wrapper`'s `lookup`: `command -v`).
    Lookup,
    /// Makes an interpreter read its program from stdin (`stdin`'s `reads`: `sh -s`).
    Reads,
}

impl OptionClass {
    /// Whether options of this class take the next word (spec 04.104).
    pub fn takes_value(self) -> bool {
        matches!(
            self,
            OptionClass::Value
                | OptionClass::Dir
                | OptionClass::Requirements
                | OptionClass::With
                | OptionClass::Interpreter
                | OptionClass::Package
                | OptionClass::Module
                | OptionClass::FilesFrom
                | OptionClass::Output
                | OptionClass::Script
                | OptionClass::Split
        )
    }
}

/// A command's option vocabulary: its options by class (its model's `options`, and those its `wrapper`, `shell`
/// and `stdin` name), and how its short options are written.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(from = "OptionClasses")]
#[schemars(with = "OptionClasses", rename = "OptionClasses")]
pub struct Options {
    classes: BTreeMap<OptionClass, Vec<String>>,
    /// Several letters after one dash are several options (`-lc`); off where `stdin` says so.
    clusters: bool,
    /// Options may start with `+` (one listed does).
    plus: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { classes: BTreeMap::new(), clusters: true, plus: false }
    }
}

impl Options {
    /// The options of `class`.
    pub fn of(&self, class: OptionClass) -> &[String] {
        self.classes.get(&class).map_or(&[], Vec::as_slice)
    }

    /// Whether some class lists the option `name` (spec 04.104).
    pub fn lists(&self, name: &str) -> bool {
        self.classes.values().flatten().any(|x| x == name)
    }

    /// Whether the option `name` takes the next word (spec 04.104).
    pub fn takes_value(&self, name: &str) -> bool {
        self.classes.iter().any(|(c, list)| c.takes_value() && list.iter().any(|x| x == name))
    }

    /// Whether several letters after one dash are several options.
    pub fn clusters(&self) -> bool {
        self.clusters
    }

    /// Whether options may start with `+`.
    pub fn plus(&self) -> bool {
        self.plus
    }

    fn add(&mut self, class: OptionClass, list: Option<Vec<String>>) {
        let list = list.unwrap_or_default();
        if !list.is_empty() {
            self.plus |= list.iter().any(|o| o.starts_with('+'));
            self.classes.entry(class).or_default().extend(list);
        }
    }
}

/// Option classes: the first nine take the next word, the others take none.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct OptionClasses {
    value: Option<Vec<String>>,
    dir: Option<Vec<String>>,
    requirements: Option<Vec<String>>,
    with: Option<Vec<String>>,
    interpreter: Option<Vec<String>>,
    package: Option<Vec<String>>,
    module: Option<Vec<String>>,
    files_from: Option<Vec<String>>,
    output: Option<Vec<String>>,
    editable: Option<Vec<String>>,
    elsewhere: Option<Vec<String>>,
    dry_run: Option<Vec<String>>,
    program: Option<Vec<String>>,
    writes: Option<Vec<String>>,
    locked: Option<Vec<String>>,
}

impl From<OptionClasses> for Options {
    fn from(w: OptionClasses) -> Options {
        let mut options = Options::default();
        for (class, list) in [
            (OptionClass::Value, w.value),
            (OptionClass::Dir, w.dir),
            (OptionClass::Requirements, w.requirements),
            (OptionClass::With, w.with),
            (OptionClass::Interpreter, w.interpreter),
            (OptionClass::Package, w.package),
            (OptionClass::Module, w.module),
            (OptionClass::FilesFrom, w.files_from),
            (OptionClass::Output, w.output),
            (OptionClass::Editable, w.editable),
            (OptionClass::Elsewhere, w.elsewhere),
            (OptionClass::DryRun, w.dry_run),
            (OptionClass::Program, w.program),
            (OptionClass::Writes, w.writes),
            (OptionClass::Locked, w.locked),
        ] {
            options.add(class, list);
        }
        options
    }
}

/// A place a launcher's binary is installed in, relative to a directory (`node_modules/.bin/{name}`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    /// The path, `{name}` standing for the binary.
    pub path: Template<InstalledHole>,
    /// Installed means an executable file there; otherwise any path.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub executable: bool,
}

/// The initializer package a `create` runs (`create-{name}`, `@{scope}/create`, `@{scope}/create-{name}`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Initializer {
    /// For a bare name.
    pub name: Template<InstalledHole>,
    /// For `@scope`.
    pub scope: Template<ScopeHole>,
    /// For `@scope/name`.
    pub scoped: Template<ScopedHole>,
}

impl Initializer {
    /// The package `create x` runs.
    pub fn package(&self, x: &str) -> String {
        match x.strip_prefix('@').map(|scope| scope.split_once('/').ok_or(scope)) {
            None => self.name.fill(|InstalledHole::Name| x.into()),
            Some(Err(scope)) => self.scope.fill(|ScopeHole::Scope| scope.into()),
            Some(Ok((scope, name))) => self.scoped.fill(|hole| match hole {
                ScopedHole::Scope => scope.into(),
                ScopedHole::Name => name.into(),
            }),
        }
    }
}

/// What a launcher runs and where it finds it (spec 06, `exec`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(clippy::struct_excessive_bools, reason = "one field per marker of the file (06 Formats)")]
pub struct Exec {
    /// Always fetches what it runs.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub always: bool,
    /// Where an installed binary is found.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Vec<Installed>>")]
    pub installed: Vec<Installed>,
    /// `@scope/name` is a name.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub scoped: bool,
    /// A path runs a local file.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub paths: bool,
    /// How a spec that is not a bare name is described.
    pub remote: Option<String>,
    /// Module prefixes that are fetched (a module launcher).
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Vec<String>>")]
    pub fetches: Vec<String>,
    /// Reads its package options after the command name too, up to `--`.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub late_options: bool,
    /// The initializer of a `create`.
    pub initializer: Option<Initializer>,
    /// The host `user/repo` templates come from.
    pub templates: Option<String>,
}

/// A subcommand (spec 06, `subcommands`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Subcommand {
    /// Its names, each split into words (`tool run` → `[tool, run]`).
    #[serde(rename = "sub", deserialize_with = "names")]
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub names: Vec<Vec<String>>,
    /// What it does.
    pub does: Option<Does>,
    /// Its options.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Options>")]
    pub options: Options,
    /// What it launches.
    pub exec: Option<Exec>,
    /// It installs into another environment than the project's.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub elsewhere: bool,
    /// Positionals before its paths (`git checkout <ref> <path>`).
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<u32>")]
    pub leading: usize,
}

fn names<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<String>>, D::Error> {
    let names = Vec::<String>::deserialize(d)?;
    Ok(names.iter().map(|n| n.split_whitespace().map(str::to_owned).collect()).collect())
}

impl Subcommand {
    /// Its first name, as written.
    pub fn first_name(&self) -> String {
        self.names.first().map(|n| n.join(" ")).unwrap_or_default()
    }
}

/// The command with no subcommand and only these options (spec 06, `alone`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Alone {
    /// What it does then.
    pub does: Does,
    /// The options it may have.
    pub options: Vec<String>,
}

/// A wrapper: the command runs another command after its own options (spec 06, `wrapper`). Its options are in the
/// model's vocabulary: `value`, `chdir` as `dir`, `split` and `lookup`.
#[derive(Debug, Clone, Copy)]
pub struct Wrapper {
    /// Whether one operand comes before the wrapped command (`timeout 5 cmd`).
    pub operand: bool,
}

/// The manager that owns what the commands `managed_by` its fact install (spec 06, `manager`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manager {
    /// The fact naming the manager; its value meaning this manager is the command's name.
    #[schemars(with = "String")]
    pub fact: FactName,
    /// The reason of a refusal (`{other}`).
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub reason: Template<OtherHole>,
    /// The detail of a refusal (`{command}`, `{other}`).
    pub detail: Option<Template<BypassHole>>,
    /// The manager's command that adds packages.
    pub add: Option<String>,
    /// The manager's command that installs the project.
    pub sync: Option<String>,
    /// The manager's option that takes a requirements file.
    pub requirements: Option<String>,
}

/// Dependencies declared in files, for the values of a fact (spec 06, `declared`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Declared {
    /// The fact.
    #[schemars(with = "String")]
    pub fact: FactName,
    /// The values that mean "declared in files".
    pub values: Vec<String>,
    /// The reason of a refusal.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub reason: String,
    /// The detail (`{packages}`, `{pinned}`, `{names}`).
    pub detail: Template<DeclaredHole>,
    /// The pin operator (`==`).
    pub pin: Option<String>,
    /// Where a requirement's version constraint starts.
    pub spec: Option<Pattern>,
}

/// A command line a command runs besides its command positions (spec 06 `shell`, `interprets`, `nested`,
/// `wrapper.split`; 04.99, 04.106). Each is a text the walk parses as a nested script.
#[derive(Debug, Clone)]
pub enum Runs {
    /// The value of a `script` option, or of a `split` option with the words after it, read up to the first
    /// positional word. With `applets`, only after one of them (`busybox sh`); a positional word is a script file
    /// when `files`, and the command then reads no input.
    Script {
        /// Whether a positional word is a script file.
        files: bool,
        /// Applets that are shells; empty: the command itself is.
        applets: Vec<String>,
    },
    /// What it reads on its input when it is given no script: a heredoc, a here-string, text piped in.
    Input,
    /// Its arguments, joined, run in the shell that runs it (`eval`).
    Arguments,
    /// The words after one of `after`, up to one of `until` (`find . -exec rm {} ;`).
    Between {
        /// The arguments that start a nested command.
        after: Vec<String>,
        /// The arguments that end it.
        until: Vec<String>,
    },
}

/// How a command reads its program from stdin (spec 06, `stdin`; 04.107). Its options are in the model's
/// vocabulary: `value`, `program`, `reads`.
#[derive(Debug, Clone, Default)]
pub struct Stdin {
    /// Words that may come once before the script (`bun run -`).
    pub before: Vec<String>,
}

/// The operand naming the file a command writes (spec 06, `output`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Output {
    /// The last of several, or each other's name below it when it is a directory (`cp a b`).
    Last,
    /// The one starting with this (`dd of=x`).
    Prefix(String),
}

/// What the guard knows about a command line beyond the shell. Its name is the file stem.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "CommandFile")]
#[schemars(with = "CommandFile")]
#[expect(clippy::struct_excessive_bools, reason = "one field per marker of the file (06 Formats)")]
pub struct Command {
    /// The other names it answers to.
    pub aliases: Vec<String>,
    /// Also matches its name followed by a version (`python3.12`, 04.103).
    pub versioned: bool,
    /// A word in the subcommand's place runs the project's binary of that name.
    pub bins: bool,
    /// It belongs to an environment: run by a path, it installs into that environment.
    pub environment: bool,
    /// Options before the subcommand (all options for a command without subcommands), with its wrapper's, shell's
    /// and stdin's.
    pub options: Options,
    /// What it does, without subcommands.
    pub does: Option<Does>,
    /// The operand naming the file it writes, without subcommands.
    pub output: Option<Output>,
    /// What it launches, without subcommands.
    pub exec: Option<Exec>,
    /// Its subcommands.
    pub subcommands: Vec<Subcommand>,
    /// What it does alone.
    pub alone: Option<Alone>,
    /// The command it wraps.
    pub wrapper: Option<Wrapper>,
    /// The variable naming the environment it installs into.
    pub environment_var: Option<String>,
    /// The fact naming the manager that owns what it installs.
    pub managed_by: Option<FactName>,
    /// The manager it is.
    pub manager: Option<Manager>,
    /// Declared dependencies.
    pub declared: Vec<Declared>,
    /// Argument prefixes naming a local package.
    pub local: Vec<String>,
    /// The command lines it runs besides its command positions.
    pub runs: Vec<Runs>,
    /// How it reads its program from stdin.
    pub stdin: Option<Stdin>,
}

impl Command {
    /// The longest subcommand matching the start of `words` (spec 04.103), and how many words it takes.
    pub fn subcommand<S: AsRef<str>>(&self, words: &[S]) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize)> = None;
        for (i, s) in self.subcommands.iter().enumerate() {
            for name in &s.names {
                let n = name.len();
                if n <= words.len()
                    && name.iter().zip(words).all(|(p, w)| p == w.as_ref())
                    && best.is_none_or(|(_, m)| n > m)
                {
                    best = Some((i, n));
                }
            }
        }
        best
    }

    /// Whether it, or one of its subcommands, launches packages.
    pub fn launches(&self) -> bool {
        self.does.is_some_and(Does::launches) || self.subcommands.iter().any(|s| s.does.is_some_and(Does::launches))
    }

    /// The first words of its launching subcommands.
    pub fn launching_words(&self) -> impl Iterator<Item = &str> {
        self.subcommands
            .iter()
            .filter(|s| s.does.is_some_and(Does::launches))
            .flat_map(|s| s.names.iter().filter_map(|n| n.first().map(String::as_str)))
    }
}

/// The shape of `commands/<cmd>.yaml`: the options and nested command lines of `wrapper`, `shell`, `interprets`,
/// `nested` and `stdin` are read into [`Command::options`] and [`Command::runs`].
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CommandFile {
    aliases: Option<Vec<String>>,
    versioned: Option<True>,
    options: Option<Options>,
    does: Option<Does>,
    output: Option<Output>,
    subcommands: Option<Vec<Subcommand>>,
    exec: Option<Exec>,
    bins: Option<True>,
    alone: Option<Alone>,
    wrapper: Option<WrapperFile>,
    environment: Option<True>,
    environment_var: Option<String>,
    managed_by: Option<String>,
    manager: Option<Manager>,
    declared: Option<Vec<Declared>>,
    local: Option<Vec<String>>,
    shell: Option<Shell>,
    interprets: Option<Interprets>,
    nested: Option<Nested>,
    stdin: Option<StdinFile>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Wrapper")]
struct WrapperFile {
    value: Option<Vec<String>>,
    chdir: Option<Vec<String>>,
    split: Option<Vec<String>>,
    operand: Option<True>,
    lookup: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Shell {
    script: OneOrMany<String>,
    files: Option<bool>,
    applets: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Stdin")]
struct StdinFile {
    value: Option<Vec<String>>,
    program: Option<Vec<String>>,
    reads: Option<Vec<String>>,
    before: Option<Vec<String>>,
    clusters: Option<True>,
}

/// What text the command runs as a nested command line besides a `shell` script option (resolution 89).
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Interprets {
    /// What it reads on its input, when given no script (`echo 'rm -rf x' | sh`).
    Stdin,
    /// Its arguments, joined (`eval 'rm -rf x'`).
    Argument,
}

/// Commands nested in the arguments: the words after `after` up to one of `until` run (`find -exec … ;`).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Nested {
    after: OneOrMany<String>,
    #[schemars(length(min = 1))]
    until: Vec<String>,
}

impl TryFrom<CommandFile> for Command {
    type Error = String;

    fn try_from(w: CommandFile) -> Result<Command, String> {
        // One vocabulary: the options the wrapper, the shell and stdin name are classes of the command's own.
        let mut options = w.options.unwrap_or_default();
        let mut runs = Vec::new();
        let wrapper = w.wrapper.map(|x| {
            options.add(OptionClass::Value, x.value);
            options.add(OptionClass::Dir, x.chdir);
            options.add(OptionClass::Lookup, x.lookup);
            if x.split.as_ref().is_some_and(|s| !s.is_empty()) {
                options.add(OptionClass::Split, x.split);
                runs.push(Runs::Script { files: false, applets: Vec::new() });
            }
            Wrapper { operand: x.operand.is_some() }
        });
        if let Some(s) = w.shell {
            options.add(OptionClass::Script, Some(s.script.into_vec()));
            runs.push(Runs::Script { files: s.files.unwrap_or(true), applets: s.applets.unwrap_or_default() });
        }
        runs.extend(w.interprets.map(|i| match i {
            Interprets::Stdin => Runs::Input,
            Interprets::Argument => Runs::Arguments,
        }));
        runs.extend(w.nested.map(|n| Runs::Between { after: n.after.into_vec(), until: n.until }));
        let stdin = w.stdin.map(|s| {
            options.add(OptionClass::Value, s.value);
            options.add(OptionClass::Program, s.program);
            options.add(OptionClass::Reads, s.reads);
            options.clusters = s.clusters.is_some();
            Stdin { before: s.before.unwrap_or_default() }
        });
        Ok(Command {
            aliases: w.aliases.unwrap_or_default(),
            versioned: w.versioned.is_some(),
            bins: w.bins.is_some(),
            environment: w.environment.is_some(),
            options,
            does: w.does,
            output: w.output,
            exec: w.exec,
            subcommands: w.subcommands.unwrap_or_default(),
            alone: w.alone,
            wrapper,
            environment_var: w.environment_var,
            managed_by: w.managed_by.as_deref().map(FactName::parse).transpose().map_err(|e| e.to_string())?,
            manager: w.manager,
            declared: w.declared.unwrap_or_default(),
            local: w.local.unwrap_or_default(),
            runs,
            stdin,
        })
    }
}

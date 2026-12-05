//! Command models (spec 06 Formats, `commands/<cmd>.yaml`): what the guard knows about a command beyond the shell
//! grammar — its options, its subcommands and what each does, the command it wraps or runs, the environment it
//! installs into, the manager that owns what it installs, the text it runs as a script.
//!
//! forge-packs validates each model against its schema and hands it over as JSON (a hook may also read the models
//! from a build-time index without loading any pack, 06.10). This module is where that JSON becomes the domain,
//! once: [`CommandModels::from_json`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use forge_core::ids::CommandId;
use forge_packs::Catalog;
use forge_packs::ids::FactName;
use serde::Deserialize;
use serde_json::Value;

use crate::error::GuardError;

/// What a command or subcommand does (spec 06, `does`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
        matches!(
            self,
            Does::Install | Does::Add | Does::Sync | Does::Change | Does::ToolInstall
        )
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
        )
    }
}

/// Options by class.
#[derive(Debug, Clone, Default)]
pub struct Options {
    classes: BTreeMap<OptionClass, Vec<String>>,
}

impl Options {
    /// The options of `class`.
    pub fn of(&self, class: OptionClass) -> &[String] {
        self.classes.get(&class).map_or(&[], Vec::as_slice)
    }

    /// Whether `word` is an option of `class`: written as listed, or a listed long option with `=value`.
    pub fn is(&self, class: OptionClass, word: &str) -> bool {
        named(self.of(class), word)
    }

    /// Whether the option `word` (as written, without `=value`) takes the next word (spec 04.104).
    pub fn takes_value(&self, word: &str) -> bool {
        self.classes
            .iter()
            .any(|(c, list)| c.takes_value() && list.iter().any(|x| x == word))
    }
}

/// Whether `word` is one of `list`, or `--x=…` for a listed `--x`.
pub(crate) fn named(list: &[String], word: &str) -> bool {
    list.iter().any(|x| {
        x == word
            || (x.starts_with("--")
                && word
                    .strip_prefix(x.as_str())
                    .is_some_and(|r| r.starts_with('=')))
    })
}

/// How a launcher tells that a binary is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// The path exists.
    Exists,
    /// The path is an executable file.
    Executable,
}

/// A place a launcher's binary is installed in, relative to a directory (`node_modules/.bin/{name}`).
#[derive(Debug, Clone)]
pub struct Installed {
    /// The path, `{name}` standing for the binary.
    pub path: String,
    /// What counts as installed.
    pub presence: Presence,
}

/// A trait of a launcher (spec 06, `exec`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExecTrait {
    /// Always fetches what it runs.
    Always,
    /// `@scope/name` is a name.
    Scoped,
    /// A path runs a local file.
    Paths,
    /// Reads its package options after the command name too, up to `--`.
    LateOptions,
}

/// The initializer package a `create` runs (`create-{name}`, `@{scope}/create`, `@{scope}/create-{name}`).
#[derive(Debug, Clone)]
pub struct Initializer {
    /// For a bare name.
    pub name: String,
    /// For `@scope`.
    pub scope: String,
    /// For `@scope/name`.
    pub scoped: String,
}

/// What a launcher runs and where it finds it (spec 06, `exec`).
#[derive(Debug, Clone, Default)]
pub struct Exec {
    /// Its traits.
    pub traits: BTreeSet<ExecTrait>,
    /// Where an installed binary is found.
    pub installed: Vec<Installed>,
    /// How a spec that is not a bare name is described.
    pub remote: Option<String>,
    /// Module prefixes that are fetched (a module launcher).
    pub fetches: Vec<String>,
    /// The initializer of a `create`.
    pub initializer: Option<Initializer>,
    /// The host `user/repo` templates come from.
    pub templates: Option<String>,
}

impl Exec {
    /// Whether it has `t`.
    pub fn has(&self, t: ExecTrait) -> bool {
        self.traits.contains(&t)
    }
}

/// A subcommand (spec 06, `subcommands`).
#[derive(Debug, Clone)]
pub struct Subcommand {
    /// Its names, each split into words (`tool run` → `[tool, run]`).
    pub names: Vec<Vec<String>>,
    /// What it does.
    pub does: Option<Does>,
    /// Its options.
    pub options: Options,
    /// What it launches.
    pub exec: Option<Exec>,
    /// Where it installs: the project's environment or elsewhere.
    pub target: Target,
    /// Positionals before its paths (`git checkout <ref> <path>`).
    pub leading: usize,
}

impl Subcommand {
    /// Its first name, as written.
    pub fn first_name(&self) -> String {
        self.names.first().map(|n| n.join(" ")).unwrap_or_default()
    }
}

/// Where an install goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The project's environment (unless something else says otherwise).
    Project,
    /// Another environment.
    Elsewhere,
}

/// The command with no subcommand and only these options (spec 06, `alone`).
#[derive(Debug, Clone)]
pub struct Alone {
    /// What it does then.
    pub does: Does,
    /// The options it may have.
    pub options: Vec<String>,
}

/// A wrapper: the command runs another command after its own options (spec 06, `wrapper`).
#[derive(Debug, Clone, Default)]
pub struct Wrapper {
    /// Options that take the next word.
    pub value: Vec<String>,
    /// Options that take the directory the wrapped command runs in.
    pub chdir: Vec<String>,
    /// Options whose value is a command line to split (`env -S`).
    pub split: Vec<String>,
    /// Whether one operand comes before the wrapped command (`timeout 5 cmd`).
    pub operand: Operand,
    /// Options that make it only look a name up (`command -v x`).
    pub lookup: Vec<String>,
}

/// Whether a wrapper takes one operand before the wrapped command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Operand {
    /// The wrapped command follows the options.
    #[default]
    None,
    /// One operand comes first.
    One,
}

/// Whether `option` is one of `options` with its value attached (`-Cdir`, `--chdir=dir`): the value.
pub(crate) fn joined<'a>(options: &[String], option: &'a str) -> Option<&'a str> {
    options.iter().find_map(|x| {
        if x.starts_with("--") {
            option.strip_prefix(x.as_str())?.strip_prefix('=')
        } else {
            option.strip_prefix(x.as_str()).filter(|v| !v.is_empty())
        }
    })
}

/// The manager that owns what the commands `managed_by` its fact install (spec 06, `manager`).
#[derive(Debug, Clone)]
pub struct Manager {
    /// The fact naming the manager.
    pub fact: FactName,
    /// The fact's values meaning this manager; empty: the command's name.
    pub values: Vec<String>,
    /// The reason of a refusal.
    pub reason: String,
    /// The detail of a refusal (`{command}`, `{other}`).
    pub detail: Option<String>,
    /// The manager's command that adds packages.
    pub add: Option<String>,
    /// The manager's command that installs the project.
    pub sync: Option<String>,
    /// The manager's option that takes a requirements file.
    pub requirements: Option<String>,
}

/// Dependencies declared in files, for the values of a fact (spec 06, `declared`).
#[derive(Debug, Clone)]
pub struct Declared {
    /// The fact.
    pub fact: FactName,
    /// The values that mean "declared in files".
    pub values: Vec<String>,
    /// The reason of a refusal.
    pub reason: String,
    /// The detail (`{packages}`, `{pinned}`, `{names}`).
    pub detail: String,
    /// The pin operator (`==`).
    pub pin: Option<String>,
    /// Where a requirement's version constraint starts.
    pub spec: Option<regex::Regex>,
}

/// Whether a shell given a script file runs it (spec 06, `shell.files`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptFiles {
    /// A positional word is a script file: its input is then not a script.
    Run,
    /// Positional words are arguments: the input is still read.
    None,
}

/// A command that runs text as a nested command line (spec 06, `shell`; 04.106).
#[derive(Debug, Clone)]
pub struct Shell {
    /// The options whose value is the script (`-c`).
    pub script: Vec<String>,
    /// Whether a positional word is a script file.
    pub files: ScriptFiles,
    /// Applets that are shells (`busybox sh`); empty: the command itself is the shell.
    pub applets: Vec<String>,
}

/// What a command runs as a nested command line besides a `shell` script option (spec 06, `interprets`; 04.106).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interprets {
    /// What it reads on its input when it is given no script (a heredoc, a here-string, text piped in).
    Stdin,
    /// Its arguments, joined, in the shell that runs it (`eval`).
    Argument,
}

/// Commands nested in a command's arguments (spec 06, `nested`; 04.99): the words after one of `after`, up to one
/// of `until`, run as a command (`find . -exec rm {} ;`).
#[derive(Debug, Clone)]
pub struct Nested {
    /// The arguments that start a nested command.
    pub after: Vec<String>,
    /// The arguments that end it.
    pub until: Vec<String>,
}

/// How a command reads its program from stdin (spec 06, `stdin`; 04.107).
#[derive(Debug, Clone, Default)]
pub struct Stdin {
    /// Options that take the next word.
    pub value: Vec<String>,
    /// Options that give the program inline.
    pub program: Vec<String>,
    /// Options that make it read the program from stdin.
    pub reads: Vec<String>,
    /// A word that may come once before the script (`bun run -`).
    pub before: Vec<String>,
    /// How short options are written.
    pub short: ShortOptions,
}

/// How a command's short options are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortOptions {
    /// Several letters after one dash are several options.
    pub clusters: bool,
    /// Options may start with `+`.
    pub plus: bool,
}

/// One command model.
#[derive(Debug, Clone)]
pub struct CommandModel {
    /// Its command name (the file stem).
    pub name: CommandId,
    /// The other names it answers to.
    pub aliases: Vec<String>,
    /// Its traits.
    pub traits: BTreeSet<ModelTrait>,
    /// Options before the subcommand (all options for a command without subcommands).
    pub options: Options,
    /// What it does, without subcommands.
    pub does: Option<Does>,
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
    /// The text it runs as a script.
    pub shell: Option<Shell>,
    /// What else it runs as a nested command line.
    pub interprets: Option<Interprets>,
    /// The commands nested in its arguments.
    pub nested: Option<Nested>,
    /// How it reads its program from stdin.
    pub stdin: Option<Stdin>,
}

/// A trait of a command model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ModelTrait {
    /// Also matches its name followed by a version (`python3.12`, 04.103).
    Versioned,
    /// A word in the subcommand's place runs the project's binary of that name.
    Bins,
    /// It belongs to an environment: run by a path, it installs into that environment.
    Environment,
}

impl CommandModel {
    /// Whether it has `t`.
    pub fn has(&self, t: ModelTrait) -> bool {
        self.traits.contains(&t)
    }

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

    /// What it does when run with `args` (the words after its name): its longest matching subcommand's `does`, else
    /// its own.
    pub fn does_with<S: AsRef<str>>(&self, args: &[S]) -> Option<Does> {
        match self.subcommand(args) {
            Some((i, _)) => self.subcommands[i].does,
            None => self.does,
        }
    }

    /// Whether it, or one of its subcommands, launches packages.
    pub fn launches(&self) -> bool {
        self.does.is_some_and(Does::launches)
            || self
                .subcommands
                .iter()
                .any(|s| s.does.is_some_and(Does::launches))
    }

    /// The first words of its launching subcommands.
    pub fn launching_words(&self) -> impl Iterator<Item = &str> {
        self.subcommands
            .iter()
            .filter(|s| s.does.is_some_and(Does::launches))
            .flat_map(|s| s.names.iter().filter_map(|n| n.first().map(String::as_str)))
    }
}

/// Every command model, by command name and alias.
#[derive(Debug, Clone, Default)]
pub struct CommandModels {
    models: BTreeMap<CommandId, Arc<CommandModel>>,
    names: HashMap<String, CommandId>,
}

impl CommandModels {
    /// No model: every command is read by the shell grammar alone.
    pub fn none() -> CommandModels {
        CommandModels::default()
    }

    /// The command models of a catalog.
    pub fn from_catalog(catalog: &Catalog) -> Result<CommandModels, GuardError> {
        CommandModels::from_json(catalog.commands().map(|m| (&m.id, m.model.value())))
    }

    /// The command models, each its validated JSON (spec 06 Formats).
    pub fn from_json<'a>(
        models: impl IntoIterator<Item = (&'a CommandId, &'a Value)>,
    ) -> Result<CommandModels, GuardError> {
        let mut out = CommandModels::default();
        for (id, json) in models {
            let wire = wire::Model::deserialize(json).map_err(|source| GuardError::Model {
                command: id.clone(),
                source,
            })?;
            let model = wire.into_model(id)?;
            out.models.insert(id.clone(), Arc::new(model));
        }
        // A model's own name wins over another's alias.
        for id in out.models.keys() {
            out.names.insert(id.as_str().to_owned(), id.clone());
        }
        for (id, m) in &out.models {
            for a in &m.aliases {
                match out.names.get(a) {
                    Some(prev) if prev.as_str() == a => {}
                    Some(prev) => {
                        return Err(GuardError::Alias {
                            name: a.clone(),
                            first: prev.clone(),
                            second: id.clone(),
                        });
                    }
                    None => {
                        out.names.insert(a.clone(), id.clone());
                    }
                }
            }
        }
        Ok(out)
    }

    /// The model of the command `name` (a basename): by name or alias, else, for a versioned model, by the name
    /// without its version (`python3.12`, `pip3`; 04.103).
    pub fn get(&self, name: &str) -> Option<&CommandModel> {
        self.exact(name)
            .or_else(|| self.versioned_base(name).and_then(|b| self.exact(b)))
    }

    /// The name of the versioned command `name` is a versioned name of (`python` for `python3.12`, 04.103); `None`
    /// when `name` is itself a model's name or no versioned model has it.
    pub fn versioned_base<'n>(&self, name: &'n str) -> Option<&'n str> {
        if self.exact(name).is_some() {
            return None;
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        (!base.is_empty() && base != name)
            .then_some(base)
            .filter(|b| self.exact(b).is_some_and(|m| m.has(ModelTrait::Versioned)))
    }

    fn exact(&self, name: &str) -> Option<&CommandModel> {
        self.names
            .get(name)
            .and_then(|id| self.models.get(id))
            .map(Arc::as_ref)
    }

    /// Every model, in name order.
    pub fn iter(&self) -> impl Iterator<Item = &CommandModel> {
        self.models.values().map(Arc::as_ref)
    }

    /// The models that are a manager of `fact` or declare dependencies for it, in name order.
    pub fn managing<'a>(
        &'a self,
        fact: &'a FactName,
    ) -> impl Iterator<Item = &'a CommandModel> + 'a {
        self.iter().filter(move |m| {
            m.manager.as_ref().is_some_and(|x| &x.fact == fact)
                || m.declared.iter().any(|d| &d.fact == fact)
        })
    }
}

/// The JSON shape of `commands/<cmd>.yaml`, read once into [`CommandModel`].
mod wire {
    use std::collections::{BTreeMap, BTreeSet};

    use forge_core::ids::CommandId;
    use forge_packs::ids::FactName;
    use serde::Deserialize;

    use super::{
        Alone, CommandModel, Declared, Does, Exec, ExecTrait, Initializer, Installed, Interprets,
        Manager, ModelTrait, Nested, Operand, OptionClass, Options, Presence, ScriptFiles, Shell, ShortOptions,
        Stdin, Subcommand, Target, Wrapper,
    };
    use crate::error::GuardError;

    /// A marker: present means `true`.
    #[derive(Debug, Clone, Copy, Default, Deserialize)]
    #[serde(transparent)]
    pub(super) struct Mark(bool);

    #[derive(Debug, Clone, Deserialize)]
    #[serde(untagged)]
    pub(super) enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }

    impl OneOrMany {
        fn into_vec(self) -> Vec<String> {
            match self {
                OneOrMany::One(x) => vec![x],
                OneOrMany::Many(v) => v,
            }
        }
    }

    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    pub(super) struct Model {
        aliases: Vec<String>,
        versioned: Mark,
        options: OptionsW,
        does: Option<Does>,
        subcommands: Vec<SubW>,
        exec: Option<ExecW>,
        bins: Mark,
        alone: Option<AloneW>,
        wrapper: Option<WrapperW>,
        environment: Mark,
        environment_var: Option<String>,
        managed_by: Option<String>,
        manager: Option<ManagerW>,
        declared: Vec<DeclaredW>,
        local: Vec<String>,
        shell: Option<ShellW>,
        interprets: Option<Interprets>,
        nested: Option<NestedW>,
        stdin: Option<StdinW>,
    }

    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct OptionsW {
        value: Vec<String>,
        dir: Vec<String>,
        requirements: Vec<String>,
        with: Vec<String>,
        interpreter: Vec<String>,
        package: Vec<String>,
        module: Vec<String>,
        files_from: Vec<String>,
        editable: Vec<String>,
        elsewhere: Vec<String>,
        dry_run: Vec<String>,
        program: Vec<String>,
        writes: Vec<String>,
        locked: Vec<String>,
    }

    impl OptionsW {
        fn into_options(self) -> Options {
            let pairs = [
                (OptionClass::Value, self.value),
                (OptionClass::Dir, self.dir),
                (OptionClass::Requirements, self.requirements),
                (OptionClass::With, self.with),
                (OptionClass::Interpreter, self.interpreter),
                (OptionClass::Package, self.package),
                (OptionClass::Module, self.module),
                (OptionClass::FilesFrom, self.files_from),
                (OptionClass::Editable, self.editable),
                (OptionClass::Elsewhere, self.elsewhere),
                (OptionClass::DryRun, self.dry_run),
                (OptionClass::Program, self.program),
                (OptionClass::Writes, self.writes),
                (OptionClass::Locked, self.locked),
            ];
            Options {
                classes: pairs
                    .into_iter()
                    .filter(|(_, v)| !v.is_empty())
                    .collect::<BTreeMap<_, _>>(),
            }
        }
    }

    #[derive(Debug, Deserialize)]
    struct SubW {
        sub: Vec<String>,
        does: Option<Does>,
        #[serde(default)]
        options: OptionsW,
        exec: Option<ExecW>,
        #[serde(default)]
        elsewhere: Mark,
        #[serde(default)]
        leading: u32,
    }

    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct ExecW {
        always: Mark,
        installed: Vec<InstalledW>,
        scoped: Mark,
        paths: Mark,
        remote: Option<String>,
        fetches: Vec<String>,
        late_options: Mark,
        initializer: Option<InitializerW>,
        templates: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    struct InstalledW {
        path: String,
        #[serde(default)]
        executable: Mark,
    }

    #[derive(Debug, Deserialize)]
    struct InitializerW {
        name: String,
        scope: String,
        scoped: String,
    }

    impl ExecW {
        fn into_exec(self) -> Exec {
            let traits = [
                (ExecTrait::Always, self.always),
                (ExecTrait::Scoped, self.scoped),
                (ExecTrait::Paths, self.paths),
                (ExecTrait::LateOptions, self.late_options),
            ]
            .into_iter()
            .filter_map(|(t, Mark(on))| on.then_some(t))
            .collect::<BTreeSet<_>>();
            Exec {
                traits,
                installed: self
                    .installed
                    .into_iter()
                    .map(|i| Installed {
                        path: i.path,
                        presence: if i.executable.0 {
                            Presence::Executable
                        } else {
                            Presence::Exists
                        },
                    })
                    .collect(),
                remote: self.remote,
                fetches: self.fetches,
                initializer: self.initializer.map(|i| Initializer {
                    name: i.name,
                    scope: i.scope,
                    scoped: i.scoped,
                }),
                templates: self.templates,
            }
        }
    }

    #[derive(Debug, Deserialize)]
    struct AloneW {
        does: Does,
        #[serde(default)]
        options: Vec<String>,
    }

    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct WrapperW {
        value: Vec<String>,
        chdir: Vec<String>,
        split: Vec<String>,
        operand: Mark,
        lookup: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    struct ManagerW {
        fact: String,
        #[serde(default)]
        values: Vec<String>,
        reason: String,
        detail: Option<String>,
        add: Option<String>,
        sync: Option<String>,
        requirements: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    struct DeclaredW {
        fact: String,
        values: Vec<String>,
        reason: String,
        detail: String,
        pin: Option<String>,
        spec: Option<String>,
    }

    #[derive(Debug, Deserialize)]
    struct ShellW {
        script: OneOrMany,
        files: Option<bool>,
        #[serde(default)]
        applets: Vec<String>,
    }

    #[derive(Debug, Deserialize)]
    struct NestedW {
        after: OneOrMany,
        until: Vec<String>,
    }

    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct StdinW {
        value: Vec<String>,
        program: Vec<String>,
        reads: Vec<String>,
        before: Vec<String>,
        clusters: Mark,
    }

    impl Model {
        pub(super) fn into_model(self, id: &CommandId) -> Result<CommandModel, GuardError> {
            let fact = |s: &str| {
                FactName::parse(s).map_err(|e| GuardError::Name {
                    command: id.clone(),
                    message: e.to_string(),
                })
            };
            let traits = [
                (ModelTrait::Versioned, self.versioned),
                (ModelTrait::Bins, self.bins),
                (ModelTrait::Environment, self.environment),
            ]
            .into_iter()
            .filter_map(|(t, Mark(on))| on.then_some(t))
            .collect();
            let manager = match self.manager {
                Some(m) => Some(Manager {
                    fact: fact(&m.fact)?,
                    values: m.values,
                    reason: m.reason,
                    detail: m.detail,
                    add: m.add,
                    sync: m.sync,
                    requirements: m.requirements,
                }),
                None => None,
            };
            let mut declared = Vec::new();
            for d in self.declared {
                let spec = match d.spec {
                    Some(s) => Some(regex::Regex::new(&s).map_err(|e| GuardError::Name {
                        command: id.clone(),
                        message: format!("declared spec {s:?} does not compile: {e}"),
                    })?),
                    None => None,
                };
                declared.push(Declared {
                    fact: fact(&d.fact)?,
                    values: d.values,
                    reason: d.reason,
                    detail: d.detail,
                    pin: d.pin,
                    spec,
                });
            }
            Ok(CommandModel {
                name: id.clone(),
                aliases: self.aliases,
                traits,
                options: self.options.into_options(),
                does: self.does,
                exec: self.exec.map(ExecW::into_exec),
                subcommands: self
                    .subcommands
                    .into_iter()
                    .map(|s| Subcommand {
                        names: s
                            .sub
                            .iter()
                            .map(|n| n.split_whitespace().map(str::to_owned).collect())
                            .collect(),
                        does: s.does,
                        options: s.options.into_options(),
                        exec: s.exec.map(ExecW::into_exec),
                        target: if s.elsewhere.0 {
                            Target::Elsewhere
                        } else {
                            Target::Project
                        },
                        leading: s.leading as usize,
                    })
                    .collect(),
                alone: self.alone.map(|a| Alone {
                    does: a.does,
                    options: a.options,
                }),
                wrapper: self.wrapper.map(|w| Wrapper {
                    value: w.value,
                    chdir: w.chdir,
                    split: w.split,
                    operand: if w.operand.0 {
                        Operand::One
                    } else {
                        Operand::None
                    },
                    lookup: w.lookup,
                }),
                environment_var: self.environment_var,
                managed_by: self.managed_by.as_deref().map(fact).transpose()?,
                manager,
                declared,
                local: self.local,
                shell: self.shell.map(|s| Shell {
                    script: s.script.into_vec(),
                    files: if s.files.unwrap_or(true) {
                        ScriptFiles::Run
                    } else {
                        ScriptFiles::None
                    },
                    applets: s.applets,
                }),
                interprets: self.interprets,
                nested: self.nested.map(|n| Nested {
                    after: n.after.into_vec(),
                    until: n.until,
                }),
                stdin: self.stdin.map(|s| {
                    let plus = s.value
                            .iter()
                            .chain(&s.program)
                            .chain(&s.reads)
                            .any(|o| o.starts_with('+'));
                    Stdin {
                        value: s.value,
                        program: s.program,
                        reads: s.reads,
                        before: s.before,
                        short: ShortOptions {
                            clusters: s.clusters.0,
                            plus,
                        },
                    }
                }),
            })
        }
    }
}

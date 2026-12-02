//! Command grammars (§9.7): what the guard knows of a command line's commands, as pack data. An
//! adapter (§16) declares the commands of its tool under `commands`, by command name:
//!
//! ```yaml
//! commands:
//!   npm:
//!     options: {value: [-w, --workspace], dir: [--prefix]}
//!     subcommands:
//!       - {sub: [install, i, add], does: add, options: {value: [--tag], elsewhere: [-g, --global]}}
//!       - {sub: [exec, x], does: exec, exec: {installed: [{path: "node_modules/.bin/{name}"}]}}
//!       - {sub: [run, run-script], does: run}
//!     manager: {fact: js.pm, reason: "…", detail: "`{command}` installs with {other}"}
//! ```
//!
//! The guard (forge-guard) reads it generically: which options take a value (so positionals and
//! subcommands are found), which subcommands install, add, run or launch, which binaries a
//! launcher resolves, which commands only read. The built-in adapters' commands are indexed at
//! build time (`$OUT_DIR/commands.rs`) and parsed one command at a time on first use, so a hook
//! loads no pack; a project's adapters (`.forge/adapters/`, local packs) add or replace commands.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a command (or one of its subcommands) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Does {
    /// Puts the packages it names straight into the project's environment (`pip install`).
    Install,
    /// Adds the packages it names to the project's declared dependencies, and installs them
    /// (`uv add`, `npm install <pkg>`).
    Add,
    /// Installs the declared dependencies (`npm ci`, `poetry install`).
    Sync,
    /// Updates or removes declared dependencies (`pnpm update`).
    Change,
    /// Installs a tool in an environment of its own (`pipx install`).
    ToolInstall,
    /// Creates an environment (`python -m venv`, `virtualenv`); its first positional is where.
    Venv,
    /// Runs the command that follows its options (`uv run`, `npm run`, `python <script>`).
    Run,
    /// Runs a package's binary, fetched from a registry unless installed ([`Exec`]).
    Exec,
    /// Runs a package's initializer, named after its first positional ([`Exec::initializer`]).
    Create,
    /// Only reads the files it names.
    Read,
}

/// Option classes: each lists options as written (`-r`, `--requirement`); `--name=value` is the
/// option with its value. An option of a class marked "takes a value" takes the next word.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// Takes a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value: Vec<String>,
    /// Takes a value: a directory the command then runs in (`npm --prefix`, `git -C`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dir: Vec<String>,
    /// Takes a value: a requirements file whose packages it installs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<String>,
    /// Installs a local directory (`pip install -e`); add the option to `value` when it takes one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub editable: Vec<String>,
    /// Takes a value: a package installed along with the one it names (`pipx install --with`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
    /// Aims it at another place than the project's environment (`--target`, `-g`); add the
    /// option to `value` when it takes one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<String>,
    /// Takes a value: the interpreter whose environment it installs into; a path outside the
    /// repository is another environment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interpreter: Vec<String>,
    /// Does nothing (`--dry-run`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dry_run: Vec<String>,
    /// Takes a value: the package a launcher fetches to run its command (`npx --package`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package: Vec<String>,
    /// Takes a value: a module run as the command (`python -m`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module: Vec<String>,
    /// The program is the option's text, not a command (`python -c`, `-` for stdin).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub program: Vec<String>,
    /// Takes a value: a file listing the paths it acts on (`--pathspec-from-file`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_from: Vec<String>,
    /// Makes a command that reads write the files it names (`sed -i`): also as `-i.bak`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writes: Vec<String>,
    /// Makes an install take the lock file as it is (`--frozen-lockfile`, `--locked`): a `sync`
    /// without this class follows the lock by itself (`npm ci`); one with it, only with one of
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
}

impl Options {
    /// Whether `o` takes the next word as its value.
    pub fn takes_value(&self, o: &str) -> bool {
        [
            &self.value,
            &self.dir,
            &self.requirements,
            &self.with,
            &self.interpreter,
            &self.package,
            &self.module,
            &self.files_from,
        ]
        .iter()
        .any(|l| l.iter().any(|x| x == o))
    }

    /// The options that take a value.
    pub fn with_value(&self) -> Vec<String> {
        let mut out: Vec<String> = [
            &self.value,
            &self.dir,
            &self.requirements,
            &self.with,
            &self.interpreter,
            &self.package,
            &self.module,
            &self.files_from,
        ]
        .iter()
        .flat_map(|l| l.iter().cloned())
        .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// Where a launcher's command counts as installed: a path from the directory the command runs in
/// up to the repository root, `{name}` the command's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    /// The path, `{name}` the command's name (`node_modules/.bin/{name}`).
    pub path: String,
    /// The file must be executable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub executable: bool,
}

/// A package's initializer, by the name `create` is given: `{name}` (`vite` → `create-vite`);
/// a scope alone (`@scope` → `@scope/create`) and a scoped name (`@scope/x` →
/// `@scope/create-x`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Initializer {
    /// The package for a bare name (`create-{name}`).
    pub name: String,
    /// The package for a scope alone (`@{scope}/create`).
    pub scope: String,
    /// The package for a scoped name (`@{scope}/create-{name}`).
    pub scoped: String,
}

/// How a launcher (`does: exec` or `create`) finds what it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exec {
    /// It fetches what it runs every time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
    /// Where a command it runs is installed (the first one shown in findings); not installed, it
    /// is fetched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub installed: Vec<Installed>,
    /// A scoped name (`@scope/name`) names a package.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scoped: bool,
    /// A path (`./x`, `/x`, `~/x`) runs a local file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paths: bool,
    /// What a spec that is not a bare name names, in findings (`a version, URL or repository`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// It runs a module, fetched only when named with one of these prefixes (`npm:`, `https:`);
    /// any other is a local file. Its module is no command.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fetches: Vec<String>,
    /// Its options also follow the command's name, up to `--` (`npm exec`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late_options: bool,
    /// `create`: the initializer package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initializer: Option<Initializer>,
    /// `create`: a `user/repo` is a template fetched from this host (`GitHub`); a path, a local
    /// one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub templates: Option<String>,
}

/// A subcommand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sub {
    /// Its names, the first one shown; a name of several words is a nested subcommand
    /// (`pip install`, `global add`).
    pub sub: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub does: Option<Does>,
    /// Its options, after it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub options: Options,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<Exec>,
    /// It installs outside the project (`yarn global add`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub elsewhere: bool,
    /// Positionals before the paths it acts on, when paths follow them (`git checkout <ref>
    /// <path>`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub leading: u8,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// The command alone, with no subcommand and only some options (`yarn`, `yarn --immutable`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Alone {
    /// What the command alone does (`sync`: it installs the project's dependencies).
    pub does: Does,
    /// The only options it may have and still count (`[--immutable]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// The project's package manager, as a fact names it (`python.pm: uv`): what the guard's
/// `package-manager` check holds other ways into the project's packages to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manager {
    /// The fact naming the project's package manager (`python.pm`).
    pub fact: String,
    /// The fact's values naming it (default: the command's name).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    /// The reason of a refusal; `{other}`: the refused command's name.
    pub reason: String,
    /// The detail of every refusal: `{command}` (as written: `npm ci`), `{other}`. Without it,
    /// the detail names `add` or `sync` for what the refused command would have done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// How it adds a package (`uv add`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<String>,
    /// How it installs the project's environment (`uv sync`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<String>,
    /// The option by which `add` takes a requirements file (`-r`: `uv add -r <file>`); without
    /// it, `add` takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub requirements: Option<String>,
}

/// A way of declaring dependencies in files with no manager, as a fact names it
/// (`python.pm: pyproject`): an install naming a package is refused, the package declared first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Declared {
    /// The fact naming how the project declares dependencies (`python.pm`).
    pub fact: String,
    /// The fact's values meaning this way (`[pyproject]`).
    pub values: Vec<String>,
    /// The reason of a refusal: where to declare the package instead.
    pub reason: String,
    /// `{packages}`: the packages, each in backquotes; `{pinned}`: the same, each with `pin`
    /// and `<version>` when it names no exact version (its text before `spec`, extras kept);
    /// `{names}`: the packages as written.
    pub detail: String,
    /// How a requirement names an exact version (`==`): for `{pinned}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// Where a requirement's version constraint starts, a regular expression (`[<>=!~;]`): for
    /// `{pinned}`, the requirement before it (`requests[security]>=2` → `requests[security]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
}

/// How an interpreter reads its program: given none (no script, no inline program), it runs
/// what it reads on stdin (`curl … | bash`). A word `-` is stdin; after `--` the next word is
/// the script; a positional word is the script (or a subcommand); `--x=v` is the option `--x`.
/// A word starting with `+` is an option where one of the lists names such an option (`+o`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stdin {
    /// Options that take the next word as their value (`-o`, `+o`, `--rcfile`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value: Vec<String>,
    /// Options with which it runs no program from stdin: an inline program (`-c`, `-e`,
    /// `--eval`), or an option it rejects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub program: Vec<String>,
    /// Options with which it reads its program from stdin whatever follows (a shell's `-s`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    /// A short option word of several letters is that many options (`-xc`: `-x` and `-c`);
    /// otherwise its first letter is the option and the rest its value (`-cprint(1)`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clusters: bool,
    /// Words that may come once before the script (`bun run -`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<String>,
}

impl Stdin {
    /// Whether a word starting with `+` is an option.
    pub fn plus_options(&self) -> bool {
        self.value
            .iter()
            .chain(&self.program)
            .chain(&self.reads)
            .any(|o| o.starts_with('+'))
    }

    fn check(&self, name: &str) -> Result<(), String> {
        for o in self.value.iter().chain(&self.program).chain(&self.reads) {
            if o.len() < 2 || !o.starts_with(['-', '+']) {
                return Err(format!("{name}: stdin: {o:?} is no option"));
            }
        }
        for o in self.program.iter().chain(&self.reads) {
            if !o.starts_with("--") && o.len() != 2 {
                return Err(format!(
                    "{name}: stdin: {o:?}: a short option of `program` or `reads` is one letter"
                ));
            }
        }
        if self
            .before
            .iter()
            .any(|w| w.is_empty() || w.starts_with(['-', '+']))
        {
            return Err(format!("{name}: stdin: `before` lists words, not options"));
        }
        Ok(())
    }
}

/// A command's grammar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cli {
    /// Also run as its name followed by a version (`python3.12`, `pip3`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub versioned: bool,
    /// Its options: before its subcommand, or all of them for a command without subcommands.
    #[serde(default, skip_serializing_if = "is_default")]
    pub options: Options,
    /// What the command does itself (one without subcommands: `npx`, `cat`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub does: Option<Does>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<Exec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subcommands: Vec<Sub>,
    /// A word in its subcommand's place that is none of them runs the project's binary of that
    /// name (`pnpm vitest`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bins: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alone: Option<Alone>,
    /// Run by a path, that path names the environment it installs into (`/tmp/venv/bin/pip`);
    /// so does a runner of it (`/tmp/venv/bin/python -m pip`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub environment: bool,
    /// What it installs are the project's packages, which the manager this fact names owns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<Manager>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared: Vec<Declared>,
    /// It is an interpreter that runs what it reads on stdin when given no program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<Stdin>,
    /// Prefixes of an argument naming a local package rather than one of a registry (`file:`,
    /// `link:`); a path (`./x`, `/x`, `~/x`) always does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<String>,
    /// The environment variable naming the environment it installs into (`VIRTUAL_ENV`): set
    /// on its command line to a path outside the repository, that environment is not the
    /// project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_var: Option<String>,
    /// It runs shell text the guard reads as a nested command line (§9.7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<Shell>,
    /// It runs the command that follows its own options (§9.7: `sudo`, `env`, `xargs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapper: Option<Wrapper>,
}

/// A command that runs another (§9.7): the guard reads the command after its options. An option
/// not listed takes no value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Wrapper {
    /// Its options that take the next word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value: Vec<String>,
    /// Its options naming the directory the command runs in: the next word, or joined
    /// (`-D/x`, `--chdir=/x`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chdir: Vec<String>,
    /// Its options whose value, and the words after it, are a command line the guard reads
    /// (`env -S '…'`; also joined: `-S…`, `--split-string=…`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub split: Vec<String>,
    /// Its first operand is its own (`timeout 5 <command>`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub operand: bool,
    /// Followed by one of these, it runs nothing: it looks a name up (`command -v`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lookup: Vec<String>,
}

impl Wrapper {
    /// The value of a joined `chdir` (`-D/x`, `--chdir=/x`) or `split` option.
    pub fn joined<'a>(options: &[String], o: &'a str) -> Option<&'a str> {
        options.iter().find_map(|x| {
            if x.starts_with("--") {
                o.strip_prefix(x.as_str())?.strip_prefix('=')
            } else {
                o.strip_prefix(x.as_str()).filter(|v| !v.is_empty())
            }
        })
    }
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// A shell (§9.7): the value of `script` is shell text the guard parses as a nested command line
/// (`sh -c '…'`, also in a cluster of short options: `-ec`); given neither that nor a script file
/// (a positional word), it runs what it reads on its input (a heredoc, `echo … | sh`), which the
/// guard parses too. Long options are skipped, `--` too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    /// The short option whose value is the script (`-c`).
    #[schemars(pattern(r"^-[A-Za-z]$"))]
    pub script: String,
    /// A positional word is its script file; `false`: an operand that is not (su's user).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub files: bool,
    /// Its first word names the shell it runs (`busybox sh`): options are read after it, and
    /// none after another word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applets: Vec<String>,
}

impl Cli {
    /// The subcommand at `words` (the words after the command's own options), and how many words
    /// name it: the longest name that matches.
    pub fn sub<'a, S: AsRef<str>>(&'a self, words: &[S]) -> Option<(&'a Sub, usize)> {
        let mut best: Option<(&Sub, usize)> = None;
        for s in &self.subcommands {
            for name in &s.sub {
                let parts: Vec<&str> = name.split(' ').collect();
                let n = parts.len();
                if n <= words.len()
                    && parts.iter().zip(words).all(|(p, w)| *p == w.as_ref())
                    && best.is_none_or(|(_, m)| n > m)
                {
                    best = Some((s, n));
                }
            }
        }
        best
    }

    /// What is wrong with it beyond its fields' types.
    pub fn check(&self, name: &str) -> Result<(), String> {
        if let Some(w) = &self.wrapper
            && let Some(o) = w
                .value
                .iter()
                .chain(&w.chdir)
                .chain(&w.split)
                .chain(&w.lookup)
                .find(|o| !o.starts_with('-') || o.len() < 2)
        {
            return Err(format!("{name}: wrapper: {o:?} is not an option"));
        }
        let exec_ok = |does: Option<Does>, exec: &Option<Exec>, at: &str| {
            if matches!(does, Some(Does::Exec | Does::Create)) && exec.is_none() {
                return Err(format!("{name}{at}: `does: exec` and `create` need `exec`"));
            }
            if exec
                .as_ref()
                .is_some_and(|e| e.initializer.is_some() || e.templates.is_some())
                && does != Some(Does::Create)
            {
                return Err(format!(
                    "{name}{at}: `initializer` and `templates` are for `does: create`"
                ));
            }
            Ok(())
        };
        exec_ok(self.does, &self.exec, "")?;
        if let Some(s) = &self.stdin {
            s.check(name)?;
        }
        for s in &self.subcommands {
            if s.sub.is_empty() || s.sub.iter().any(|n| n.trim().is_empty()) {
                return Err(format!("{name}: a subcommand without a name"));
            }
            exec_ok(s.does, &s.exec, &format!(" {}", s.sub[0]))?;
        }
        for d in &self.declared {
            if d.detail.contains("{pinned}") && (d.pin.is_none() || d.spec.is_none()) {
                return Err(format!(
                    "{name}: declared: a detail with {{pinned}} needs `pin` and `spec`"
                ));
            }
            if let Some(s) = &d.spec
                && let Err(e) = regex::Regex::new(s)
            {
                return Err(format!("{name}: declared: spec: {e}"));
            }
        }
        Ok(())
    }
}

/// A built-in command as `build.rs` indexed it: its name, its adapter's tool and its grammar as
/// JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinCommand {
    pub name: &'static str,
    pub tool: &'static str,
    /// The facts its `manager` and `declared` name.
    pub facts: &'static [&'static str],
    pub json: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/commands.rs"));

/// The built-in commands, by name.
pub fn builtin_index() -> &'static [BuiltinCommand] {
    BUILTIN_COMMANDS
}

fn builtin_cli(name: &str) -> Option<Arc<Cli>> {
    static PARSED: LazyLock<Mutex<HashMap<String, Option<Arc<Cli>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(c) = PARSED.lock().ok()?.get(name) {
        return c.clone();
    }
    let parsed = BUILTIN_COMMANDS
        .binary_search_by(|b| b.name.cmp(name))
        .ok()
        .and_then(|i| serde_json::from_str::<Cli>(BUILTIN_COMMANDS[i].json).ok())
        .map(Arc::new);
    PARSED.lock().ok()?.insert(name.to_string(), parsed.clone());
    parsed
}

/// The command grammars of a repository: the built-in adapters', with its own adapters'
/// commands added or put in their place (a project adapter replacing a pack's adapter replaces
/// that adapter's commands).
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Commands {
    /// By command name; None: a built-in command a project adapter took away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub local: BTreeMap<String, Option<Cli>>,
    #[serde(skip)]
    parsed: Arc<Mutex<HashMap<String, Option<Arc<Cli>>>>>,
}

impl PartialEq for Commands {
    fn eq(&self, other: &Self) -> bool {
        self.local == other.local
    }
}

impl Commands {
    /// The built-in commands alone.
    pub fn builtin() -> Arc<Commands> {
        static BUILTIN: LazyLock<Arc<Commands>> = LazyLock::new(|| Arc::new(Commands::default()));
        BUILTIN.clone()
    }

    /// The commands with `local` added or in place of the built-in ones.
    pub fn with_local(local: BTreeMap<String, Option<Cli>>) -> Commands {
        Commands {
            local,
            parsed: Arc::default(),
        }
    }

    /// The commands of a repository's adapters: its local packs' and `.forge/adapters/`.
    pub fn of(adapters: &crate::adapter::Adapters) -> Commands {
        let mut local: BTreeMap<String, Option<Cli>> = BTreeMap::new();
        for a in adapters.local_adapters() {
            // a replaced built-in adapter's commands go with it
            for b in BUILTIN_COMMANDS.iter().filter(|b| b.tool == a.tool) {
                local.entry(b.name.to_string()).or_insert(None);
            }
            for (name, cli) in &a.commands {
                local.insert(name.clone(), Some(cli.clone()));
            }
        }
        Commands::with_local(local)
    }

    /// Whether it is the built-in commands alone.
    pub fn builtin_only(&self) -> bool {
        self.local.is_empty()
    }

    /// The grammar of the command named `name` (a basename): its own, else that of the name
    /// without a version suffix when that grammar is `versioned` (`python3.12`, `pip3`).
    pub fn get(&self, name: &str) -> Option<Arc<Cli>> {
        if let Some(c) = self.exact(name) {
            return Some(c);
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if base.is_empty() || base == name {
            return None;
        }
        self.exact(base).filter(|c| c.versioned)
    }

    fn exact(&self, name: &str) -> Option<Arc<Cli>> {
        match self.local.get(name) {
            None => builtin_cli(name),
            Some(None) => None,
            Some(Some(_)) => {
                let mut parsed = self.parsed.lock().ok()?;
                parsed
                    .entry(name.to_string())
                    .or_insert_with(|| self.local[name].clone().map(Arc::new))
                    .clone()
            }
        }
    }

    /// The commands whose grammar is a manager naming `fact`, or declares how `fact`'s values
    /// declare dependencies: (name, grammar).
    pub fn managing(&self, fact: &str) -> Vec<(String, Arc<Cli>)> {
        let mut names: Vec<String> = BUILTIN_COMMANDS
            .iter()
            .filter(|b| b.facts.contains(&fact))
            .map(|b| b.name.to_string())
            .chain(self.local.keys().cloned())
            .collect();
        names.sort();
        names.dedup();
        names
            .into_iter()
            .filter_map(|n| self.exact(&n).map(|c| (n, c)))
            .filter(|(_, c)| {
                c.manager.as_ref().is_some_and(|m| m.fact == fact)
                    || c.declared.iter().any(|d| d.fact == fact)
            })
            .collect()
    }
}

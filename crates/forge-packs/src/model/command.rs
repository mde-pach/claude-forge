//! Command models (spec 06 Formats, `commands/<cmd>.yaml`): what the guard knows about a command beyond the shell
//! grammar — how its options and operands are read, its subcommands and what each does, whose packages it installs,
//! what it downloads and what it reads as a program.
//!
//! [`Command`] is the file's type and its schema. Two notations are parsed here: the kinds of option ([`OptionKind`],
//! `<value>`, `writes`) and the operands ([`Operands`], `<path>...`).

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::fields::{True, marker, or_default, refused_at};
use crate::issues::ptr;
use crate::model::guard::Wild;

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
    /// Installs a tool for the person, whatever the project (`uv tool install`, `yarn global add`).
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

/// A kind of option (spec 06 Formats, "Kinds of option").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OptionKind {
    /// Its word says nothing more.
    Value,
    /// Its word is what the first operand is without it.
    FirstOperand,
    /// The directory the command runs in.
    Dir,
    /// A requirements file.
    Requirements,
    /// A package: installed too, or the one a launcher downloads.
    Package,
    /// The interpreter of the environment it installs into.
    Interpreter,
    /// The command it runs, from there on.
    Command,
    /// A command line it runs.
    Shell,
    /// The operands are a command line it runs.
    ShellOperands,
    /// The words up to one of its ends are a command it runs.
    Nested,
    /// Its program is given inline.
    InlineProgram,
    /// A file listing paths.
    PathsFile,
    /// A file the command writes.
    Output,
    /// Installs a local package in place.
    Editable,
    /// Aims the command at another environment than the project's.
    Elsewhere,
    /// Makes the command do nothing.
    NoOp,
    /// Makes the command change the files its operands name.
    Writes,
    /// Takes the lock as it is.
    Locked,
    /// Makes an interpreter read its program from stdin.
    Stdin,
}

/// How a kind of option is written in a file.
struct Notation {
    written: &'static str,
    kind: OptionKind,
    /// Whether its options take the next word (spec 04.104).
    takes: bool,
    says: &'static str,
}

const fn takes(written: &'static str, kind: OptionKind, says: &'static str) -> Notation {
    Notation { written, kind, takes: true, says }
}

const fn alone(written: &'static str, kind: OptionKind, says: &'static str) -> Notation {
    Notation { written, kind, takes: false, says }
}

/// Every kind of option, as a file writes it, but for [`nested_ends`]'s: the one list the loader and the schema read.
const KINDS: [Notation; 20] = [
    takes("<value>", OptionKind::Value, "Takes a value that says nothing more (`--registry x`)."),
    takes("<first-operand>", OptionKind::FirstOperand, "Takes the first operand's place (`grep -e x file`)."),
    takes("<dir>", OptionKind::Dir, "Takes the directory the command runs in (`git -C`)."),
    takes("<requirements>", OptionKind::Requirements, "Takes a requirements file (`pip -r`)."),
    takes("<package>", OptionKind::Package, "Takes a package it fetches (`npx -p`, `uv tool install --with`)."),
    takes("<interpreter>", OptionKind::Interpreter, "Takes the interpreter of the environment it installs into."),
    takes("<command>", OptionKind::Command, "Takes the command it runs, with the words after it (`python -m`)."),
    takes("<shell>", OptionKind::Shell, "Takes a command line it runs (`sh -c`, `env -S`)."),
    alone("shell", OptionKind::ShellOperands, "Makes the operands a command line it runs (`pnpm exec -c`)."),
    alone("inline-program", OptionKind::InlineProgram, "The program is given inline, not in a file (`python -c`)."),
    takes("<paths-file>", OptionKind::PathsFile, "Takes a file listing paths (`--pathspec-from-file`)."),
    takes("<output>", OptionKind::Output, "Takes a file the command writes (`git diff --output`)."),
    takes("<editable>", OptionKind::Editable, "Takes a local package it installs in place (`pip -e x`)."),
    alone("editable", OptionKind::Editable, "Installs the local package named in place (`uv add --editable`)."),
    takes("<elsewhere>", OptionKind::Elsewhere, "Takes another place than the project's environment (`pip --target`)."),
    alone("elsewhere", OptionKind::Elsewhere, "Aims it at another environment than the project's (`npm -g`)."),
    alone("no-op", OptionKind::NoOp, "Makes the command do nothing (`--dry-run`, `command -v`)."),
    alone("writes", OptionKind::Writes, "Makes it change the files its operands name (`sed -i`)."),
    alone("locked", OptionKind::Locked, "Takes the lock as it is (`--frozen-lockfile`)."),
    alone("stdin", OptionKind::Stdin, "Makes an interpreter read its program from stdin (`sh -s`)."),
];

/// What `kind` says ends the command nested in the arguments: `;` and `+` for `<command>... (;|+)`.
fn nested_ends(kind: &str) -> Option<Vec<String>> {
    let ends = kind.strip_prefix("<command>... (")?.strip_suffix(')')?;
    let ends: Vec<String> = ends.split('|').map(str::to_owned).collect();
    ends.iter().all(|e| !e.is_empty()).then_some(ends)
}

/// A command's options by kind (spec 06, `options`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(try_from = "IndexMap<String, Vec<String>>")]
pub struct Options {
    kinds: BTreeMap<OptionKind, Vec<String>>,
    /// Those that take the next word.
    valued: Vec<String>,
    /// The words that end a command nested in the arguments.
    ends: Vec<String>,
}

impl Command {
    /// The words that do `does`, for the command named `name`, and their options: the first of its subcommands that does,
    /// else the command alone.
    pub(crate) fn that(&self, name: &str, does: Does) -> Option<(String, &Options)> {
        let sub = self.subcommands.iter().find(|s| s.does == Some(does));
        let words = |s: &Subcommand| Some(format!("{name} {}", s.names.first()?.join(" ")));
        match sub {
            Some(s) => Some((words(s)?, &s.options)),
            None => (self.does == Some(does)).then(|| (name.to_owned(), &self.options)),
        }
    }
}

impl Options {
    /// The options of `kind`.
    pub fn of(&self, kind: OptionKind) -> &[String] {
        self.kinds.get(&kind).map_or(&[], Vec::as_slice)
    }

    /// Whether the option `name` is listed (spec 04.104).
    pub fn lists(&self, name: &str) -> bool {
        self.kinds.values().flatten().any(|x| x == name)
    }

    /// Whether the option `name` takes the next word (spec 04.104).
    pub fn takes_value(&self, name: &str) -> bool {
        self.valued.iter().any(|x| x == name)
    }

    /// The words that end a command nested in the arguments (`find -exec … ;`, spec 04.99).
    pub fn nested_ends(&self) -> &[String] {
        &self.ends
    }

    /// Whether options may start with `+` (one listed does).
    pub fn plus(&self) -> bool {
        self.kinds.values().flatten().any(|x| x.starts_with('+'))
    }
}

impl TryFrom<IndexMap<String, Vec<String>>> for Options {
    type Error = String;

    fn try_from(written: IndexMap<String, Vec<String>>) -> Result<Options, String> {
        let mut options = Options::default();
        for (kind, names) in written {
            if let Some(ends) = nested_ends(&kind) {
                options.ends.extend(ends);
                options.kinds.entry(OptionKind::Nested).or_default().extend(names);
                continue;
            }
            let Some(notation) = KINDS.iter().find(|n| n.written == kind) else {
                return Err(refused_at(&ptr("", &kind), format!("{kind} is no kind of option")));
            };
            if notation.takes {
                options.valued.extend(names.iter().cloned());
            }
            options.kinds.entry(notation.kind).or_default().extend(names);
        }
        Ok(options)
    }
}

impl JsonSchema for Options {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Options".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let kind = |n: &Notation| {
            let names = json!({"type": "array", "items": {"type": "string"}, "description": n.says});
            (n.written.to_owned(), names)
        };
        let properties: serde_json::Map<String, Value> = KINDS.iter().map(kind).collect();
        schemars::json_schema!({
            "type": "object",
            "additionalProperties": false,
            "properties": properties,
            "patternProperties": {r"^<command>\.\.\. \([^|)]+(\|[^|)]+)*\)$": {
                "type": "array",
                "items": {"type": "string"},
                "description": "The words after it, up to one of those between the parentheses, are a command it runs \
                                (`find -exec rm {} ;`).",
            }},
            "description": "Options by kind: a kind in `<>` takes the next word or `=value`, a bare one takes none.",
        })
    }
}

/// One operand of a command, as `operands` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
enum Operand {
    /// `<value>`: a word that says nothing more.
    Value,
    /// `<command>`: from here on, another command.
    Command,
    /// `<program>`: a file to run; a path there is a local one.
    Program,
    /// `<path>...`: files.
    Paths,
    /// `<output>`: the files the command writes, after this text (`of=<output>`).
    Output(String),
    /// `<shell>...`: a command line, its words joined.
    Shell,
}

impl TryFrom<String> for Operand {
    type Error = String;

    fn try_from(written: String) -> Result<Operand, String> {
        Ok(match written.as_str() {
            "<value>" => Operand::Value,
            "<command>" => Operand::Command,
            "<program>" => Operand::Program,
            "<path>..." => Operand::Paths,
            "<shell>..." => Operand::Shell,
            other => match other.strip_suffix("<output>") {
                Some(before) if !before.contains(['<', '>']) => Operand::Output(before.to_owned()),
                _ => {
                    return Err(format!(
                        "{other} is no operand: one of <value>, <command>, <program>, <path>..., <output>, <shell>..."
                    ));
                }
            },
        })
    }
}

/// What the words after a command's options are, in order (spec 06, `operands`).
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(try_from = "Vec<Operand>")]
#[schemars(with = "Vec<String>")]
pub struct Operands(Vec<Operand>);

impl TryFrom<Vec<Operand>> for Operands {
    type Error = String;

    fn try_from(operands: Vec<Operand>) -> Result<Operands, String> {
        let follows = |pair: &[Operand]| match pair {
            [Operand::Value, _] => true,
            [Operand::Paths, Operand::Output(before)] => before.is_empty(),
            [Operand::Program, Operand::Paths] => true,
            _ => false,
        };
        match operands.windows(2).position(|pair| !follows(pair)) {
            Some(i) => Err(refused_at(
                &ptr("", i + 1),
                "nothing is read here: only <value> has an operand after it, <program> a <path>..., and <path>... an \
                 <output>",
            )),
            None => Ok(Operands(operands)),
        }
    }
}

impl Operands {
    /// How many words come first that say nothing more.
    pub fn values(&self) -> usize {
        self.0.iter().take_while(|o| **o == Operand::Value).count()
    }

    /// Whether they are, or end with, a command to run.
    pub fn command(&self) -> bool {
        self.0.last() == Some(&Operand::Command)
    }

    /// Whether the first is a program to run.
    pub fn program(&self) -> bool {
        self.0.first() == Some(&Operand::Program)
    }

    /// Whether they are a command line, joined.
    pub fn shell(&self) -> bool {
        self.0.first() == Some(&Operand::Shell)
    }

    /// Whether files are among them.
    pub fn paths(&self) -> bool {
        self.0.contains(&Operand::Paths)
    }

    /// The text before a file they write; empty: the word is the file, after `<path>...` the last of several.
    pub fn output(&self) -> Option<&str> {
        self.0.iter().find_map(|o| if let Operand::Output(before) = o { Some(before.as_str()) } else { None })
    }
}

/// What a launcher downloads (spec 06, `downloads`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Downloads {
    /// Whatever it is given.
    Always(Always),
    /// The modules one of these matches (`npm:*`): it runs modules, not packages, and any other is a local one.
    Modules(Vec<String>),
}

/// The word `always`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline, transform = crate::fields::words)]
pub enum Always {
    /// The only word.
    Always,
}

impl Downloads {
    /// Whether it downloads the module `name`.
    pub fn module(&self, name: &str) -> bool {
        matches!(self, Downloads::Modules(patterns) if patterns.iter().any(|p| Wild::new(p).matches(name)))
    }
}

/// What a command that is given no program reads on its input (spec 06, `stdin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum Stdin {
    /// A program in its own language (`python3 -`).
    Program,
    /// A command line (`sh`).
    Shell,
}

/// Which environment a command installs into (spec 06, `environment`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline)]
pub enum EnvironmentPlace {
    /// `its-folder`: the one its own file is in, when it is run by a path.
    ItsFolder,
    /// `$NAME`: the one the variable names.
    Variable(String),
}

impl TryFrom<String> for EnvironmentPlace {
    type Error = String;

    fn try_from(written: String) -> Result<EnvironmentPlace, String> {
        match written.strip_prefix('$') {
            Some(name) if !name.is_empty() => Ok(EnvironmentPlace::Variable(name.to_owned())),
            _ if written == "its-folder" => Ok(EnvironmentPlace::ItsFolder),
            _ => Err(format!("{written} is no environment: its-folder, or a variable ($VIRTUAL_ENV)")),
        }
    }
}

/// A subcommand (spec 06, `subcommands`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Subcommand {
    /// Its names, each split into words (`tool run` → `[tool, run]`).
    #[serde(deserialize_with = "names")]
    #[schemars(with = "Vec<String>", length(min = 1))]
    pub names: Vec<Vec<String>>,
    /// What it does.
    pub does: Option<Does>,
    /// What it downloads, for `does: exec` and `create`.
    pub downloads: Option<Downloads>,
    /// Its options.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Options>")]
    pub options: Options,
    /// Its options may stand after its first operand too, up to `--` (`npm exec biome --package=x`).
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub options_anywhere: bool,
    /// What the words after its options are.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Operands>")]
    pub operands: Operands,
    /// What it reads on its input when it is given no program.
    pub stdin: Option<Stdin>,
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

/// What the guard knows about a command line beyond the shell. Its name is the file stem.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// The other names it answers to; `{version}` at the end of one stands for digits and dots (`python{version}` is
    /// `python3.12`, 04.103).
    #[serde(default, deserialize_with = "other_names")]
    #[schemars(with = "Option<Vec<String>>")]
    pub names: Vec<String>,
    /// The ecosystem whose packages it installs or runs: its manager owns them (03 `managers`).
    #[schemars(with = "Option<String>")]
    pub ecosystem: Option<crate::ids::EcosystemId>,
    /// The environment it installs into.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Vec<EnvironmentPlace>>")]
    pub environment: Vec<EnvironmentPlace>,
    /// What an argument naming a local package starts with (`file:`).
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Vec<String>>")]
    pub local: Vec<String>,
    /// What it does; beside `subcommands`, what it does alone: with no word after it, and only options listed here
    /// (`yarn --immutable`, `yarn --cwd web`).
    pub does: Option<Does>,
    /// What it downloads, for `does: exec` and `create`.
    pub downloads: Option<Downloads>,
    /// Its options; beside `subcommands`, those before the subcommand.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Options>")]
    pub options: Options,
    /// `false`: letters after one dash are one option (`node -pe`); left out, each is an option (`-yp` is `-y -p`).
    #[serde(default = "yes")]
    pub options_combine: bool,
    /// What the words after its options are; beside `subcommands`, `[<command>]` is the project's program a word
    /// that is no subcommand runs (`yarn eslint`).
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Operands>")]
    pub operands: Operands,
    /// What it reads on its input when it is given no program.
    pub stdin: Option<Stdin>,
    /// Its subcommands.
    #[serde(default, deserialize_with = "or_default")]
    #[schemars(with = "Option<Vec<Subcommand>>")]
    pub subcommands: Vec<Subcommand>,
}

fn yes() -> bool {
    true
}

/// What ends a name that stands for every version of a command.
pub(crate) const VERSION: &str = "{version}";

fn other_names<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let names = Option::<Vec<String>>::deserialize(d)?.unwrap_or_default();
    let wrong = |a: &String| a.strip_suffix(VERSION).unwrap_or(a).contains('{');
    match names.iter().position(wrong) {
        Some(i) => {
            let why = format!("only {VERSION}, at the end, can stand for a part of a name");
            Err(serde::de::Error::custom(refused_at(&ptr("", i), why)))
        }
        None => Ok(names),
    }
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

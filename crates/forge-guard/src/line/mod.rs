//! A Bash command line as the simple commands it runs (spec 04.98–04.108).
//!
//! tree-sitter-bash parses the text; [`walk`] turns its tree into [`SimpleCommand`]s: assignments, words with their
//! quoting removed, redirections, the heredoc or here-string fed to the command, the directory it runs in, and its
//! **command positions** (the command, then the command each wrapper or runner runs, as the command models say).
//! What runs is followed: lists, pipelines, subshells, substitutions, compound bodies, and what the command models
//! say runs: wrappers and runners (command positions), and the command lines a model's `runs` name (script options,
//! input, arguments, nested words), [`MAX_DEPTH`] levels deep. A command's arguments are read by one tokenizer
//! ([`args`]) over its model's option vocabulary. A tree with a syntax error is not trusted: [`lex`] splits the
//! text again, and the same reading applies. Nothing here fails or panics on any input.
//!
//! The only command names known here are the shell's own builtins ([`builtins`]); everything else comes from the
//! command models.

pub(crate) mod args;
pub(crate) mod call;
mod lex;
mod quote;
mod walk;

use std::path::{Path, PathBuf};

use crate::model::CommandModels;
use crate::touch::File;

pub use call::Call;

/// Scripts inside scripts (`sh -c "eval '…'"`) are followed this deep (spec 04.99).
pub const MAX_DEPTH: u32 = 8;

/// The shell's own builtins the reading follows. These are the shell language, not a pack's knowledge.
pub mod builtins {
    /// Move the directory later commands run in (04.101).
    pub(crate) const CHDIR: &str = "cd";
    /// Moves it too, keeping a stack of directories.
    pub(crate) const PUSHD: &str = "pushd";
    /// Leaves the directory unknown (04.101).
    pub(crate) const POPD: &str = "popd";
    /// Leave the shell, or the function: what follows does not run.
    pub(crate) const LEAVE: &[&str] = &["exit", "return"];
    /// Prints its arguments: piped into a shell, they are a script (04.99).
    pub(crate) const ECHO: &str = "echo";
    /// Set variables for later commands (`export NAME=value`).
    pub(crate) const DECLARE: &[&str] = &["export", "declare", "typeset", "readonly", "local"];
    /// Statements that only set up the commands after them (05.30): the words above, and the rest of the shell's.
    pub const SETUP: &[&str] = &[
        "cd", "pushd", "popd", "export", "declare", "typeset", "readonly", "local", "set", "unset", "source", ".",
        "true", ":",
    ];
}

/// Where a command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dir {
    /// This directory (absolute, normalised).
    Known(PathBuf),
    /// Not known before the command runs (after `cd "$X"`, `cd -`, `popd`).
    Unknown,
}

impl Dir {
    /// The directory, when known.
    pub fn known(&self) -> Option<&Path> {
        match self {
            Dir::Known(p) => Some(p),
            Dir::Unknown => None,
        }
    }
}

/// The directories a command may run in (04.101), the likeliest first: where the `cd`s before it lead, then where it runs
/// when one of them did not happen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dirs(Vec<Dir>);

impl Dirs {
    /// Past this many, the others are not told apart: one is unknown.
    const MOST: usize = 16;

    /// One directory.
    pub(crate) fn one(dir: Dir) -> Dirs {
        Dirs(vec![dir])
    }

    /// The likeliest.
    pub fn likely(&self) -> &Dir {
        self.0.first().unwrap_or(&Dir::Unknown)
    }

    /// Each.
    pub fn iter(&self) -> impl Iterator<Item = &Dir> {
        self.0.iter()
    }

    /// None: nothing runs there.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// These, then the ones of `other`.
    pub(crate) fn or(mut self, other: &Dirs) -> Dirs {
        for dir in &other.0 {
            self.add(dir.clone());
        }
        self
    }

    /// Where each leads.
    pub(crate) fn map(&self, to: impl Fn(&Dir) -> Dir) -> Dirs {
        let mut out = Dirs::default();
        for dir in &self.0 {
            out.add(to(dir));
        }
        out
    }

    fn add(&mut self, dir: Dir) {
        let dir = if self.0.len() < Dirs::MOST { dir } else { Dir::Unknown };
        if !self.0.contains(&dir) {
            self.0.push(dir);
        }
    }
}

/// A word with its quoting removed. Expansions (`$X`, `$(…)`) are kept as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Word {
    /// The text.
    pub text: String,
    /// Some part of it was quoted.
    pub quoted: bool,
    /// It holds an expansion or a substitution outside single quotes: its value is known only when it runs.
    pub dynamic: bool,
}

impl Word {
    /// An unquoted, literal word.
    pub fn plain(text: impl Into<String>) -> Word {
        Word { text: text.into(), ..Word::default() }
    }
}

/// A redirection (`>`, `>>`, `2>`, `&>`, `>&`, …) and its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// The descriptor and the operator, as written.
    pub op: String,
    /// The target.
    pub target: Word,
}

impl Redirect {
    /// Whether it writes the whole file, not at its end nor in place.
    pub(crate) fn writes_whole(&self) -> bool {
        !self.op.contains(">>") && !self.op.contains('<')
    }

    /// Whether it only reads a file.
    pub fn reads_file(&self) -> bool {
        self.op.trim_start_matches(|c: char| c.is_ascii_digit()) == "<"
    }

    /// Whether it writes a file (not a descriptor copy such as `2>&1`).
    pub fn writes_file(&self) -> bool {
        let op = self.op.trim_start_matches(|c: char| c.is_ascii_digit());
        matches!(op, ">" | ">>" | ">|" | "&>" | "&>>" | "<>")
            || (op == ">&" && !self.target.text.chars().all(|c| c.is_ascii_digit() || c == '-'))
    }
}

/// A command's place in a pipeline: the next stage reads its output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    /// The pipeline, numbered in the line.
    pub pipeline: u32,
    /// The stage, from 0.
    pub index: u32,
}

/// One simple command, or the redirections of a statement that is none (`(…) > f`, `> f`): then it has no words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleCommand {
    /// `NAME=value` before the command (and after `env`), in order.
    pub assigns: Vec<(String, String)>,
    /// Its words.
    pub words: Vec<Word>,
    /// Its redirections.
    pub redirects: Vec<Redirect>,
    /// The heredoc body or here-string fed to it.
    pub input: Option<String>,
    /// Where it may run.
    pub dirs: Dirs,
    /// Indices into `words` of its command positions (04.100): the command, then what each wrapper or runner runs.
    /// Empty for a bare assignment.
    pub positions: Vec<usize>,
    /// Its pipeline stage.
    pub stage: Option<Stage>,
    /// How deep in nested scripts it is (0: the line itself).
    pub depth: u32,
    /// The command its wrappers run: the last wrapper position, before any runner.
    pub(crate) effective: Option<usize>,
}

impl SimpleCommand {
    /// The command its wrappers run (the last wrapper position, before any runner).
    pub fn effective(&self) -> Option<usize> {
        self.effective
    }

    /// The basename of the word at `i` (`/usr/bin/git` → `git`).
    pub fn name_at(&self, i: usize) -> &str {
        self.words.get(i).map_or("", |w| basename(&w.text))
    }

    /// The words from `i` on, as a command line.
    pub fn text_from(&self, i: usize) -> String {
        let words: Vec<&str> = self.words.iter().skip(i).map(|w| w.text.as_str()).collect();
        forge_core::shell::join(&words)
    }
}

/// Where a line starts running.
#[derive(Debug, Clone)]
pub struct Start {
    /// The directory it runs in (absolute).
    pub cwd: PathBuf,
    /// The project's root (absolute): the likeliest of the directories a line does not tell.
    pub root: PathBuf,
    /// `~` and `$HOME`; `None`: a `cd ~` cannot be followed.
    pub home: Option<PathBuf>,
    /// The variables whose value is known before the line runs.
    pub variables: Vec<(String, String)>,
}

impl Start {
    /// In `dir`, itself the root, nothing known of the environment.
    pub fn at(dir: &Path) -> Start {
        Start { cwd: dir.to_path_buf(), root: dir.to_path_buf(), home: None, variables: Vec::new() }
    }
}

/// A command line, parsed.
#[derive(Debug, Clone)]
pub struct Line {
    /// The line as written.
    pub text: String,
    /// The simple commands it runs, in the order they appear.
    pub commands: Vec<SimpleCommand>,
    /// The files its commands name, and what each does to it (04.123): a command's words that are no command name and its
    /// options' values, as its command model says (09.43), and what a statement is redirected from and to.
    pub files: Vec<File>,
    /// `NAME=value` assignments that are statements of their own (`N=npx; $N cowsay`).
    pub variables: Vec<(String, String)>,
    /// The words no command holds: a `for` list's, a `case`'s, a test's.
    pub listed: Vec<Word>,
    /// The line itself has a syntax error: its commands are what the fallback splitter makes of it.
    pub syntax_error: bool,
}

impl Line {
    /// Parses `text` run from `start`, reading commands through `models`. Never fails (04.108).
    pub fn parse(text: &str, models: &CommandModels, start: &Start) -> Line {
        walk::parse(text, models, start)
    }

    /// The command after `stage` in its pipeline.
    pub fn next_stage(&self, stage: Stage) -> Option<&SimpleCommand> {
        self.commands.iter().find(|c| c.stage == Some(Stage { pipeline: stage.pipeline, index: stage.index + 1 }))
    }

    /// The value of a variable assigned as a statement, the last assignment winning.
    pub fn variable(&self, name: &str) -> Option<&str> {
        self.variables.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// The directory after `cd <target>` from `base` (04.101), home for `cd` alone: a target with an expansion other than
/// `$HOME`, a glob, a backtick or `-`, or a relative one from an unknown directory, leaves it unknown.
pub(crate) fn chdir(base: &Dir, target: Option<&str>, home: Option<&Path>) -> Dir {
    let target = target.unwrap_or("~");
    if target == "-" || target.contains(['*', '?', '`']) {
        return Dir::Unknown;
    }
    forge_core::relpath::resolve(target, base.known(), home).map_or(Dir::Unknown, Dir::Known)
}

/// Whether `s` is `NAME=value` (or `NAME+=value`).
pub(crate) fn is_assignment(s: &str) -> bool {
    let Some((name, _)) = s.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    let mut cs = name.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The last path component of a command name (`/usr/bin/git` → `git`).
pub fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// Whether `w` is written as an option (`-x`, `--x`; not `-` alone).
pub(crate) fn is_option(w: &str) -> bool {
    w.starts_with('-') && w.len() > 1
}

/// Whether `w` is written as a path: `.`, `./x`, `/x`, `~/x`.
pub(crate) fn names_path(w: &str) -> bool {
    w.starts_with(['.', '/', '~'])
}

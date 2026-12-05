//! A Bash command line as the simple commands it runs (spec 04.98–04.108).
//!
//! tree-sitter-bash parses the text; [`walk`] turns its tree into [`SimpleCommand`]s: assignments, words with their
//! quoting removed, redirections, the heredoc or here-string fed to the command, the directory it runs in, and its
//! **command positions** (the command, then the command each wrapper or runner runs, as the command models say).
//! What runs is followed: lists, pipelines, subshells, substitutions, compound bodies, `eval`, `-exec … ;` forms,
//! wrappers (`xargs`, `env -S`) and the text a model marks as shell input, [`MAX_DEPTH`] levels deep. A tree with a
//! syntax error is not trusted: [`lex`] splits the text again, and the same reading applies. Nothing here fails or
//! panics on any input.
//!
//! The only command names known here are the shell's own builtins ([`builtins`]); everything else comes from the
//! command models.

pub(crate) mod args;
pub(crate) mod call;
mod lex;
mod walk;

use std::path::{Component, Path, PathBuf};

use crate::model::CommandModels;

pub use args::Args;
pub use call::Call;

/// Scripts inside scripts (`sh -c "eval '…'"`) are followed this deep (spec 04.99).
pub const MAX_DEPTH: u32 = 8;

/// The shell's own builtins the reading follows. These are the shell language, not a pack's knowledge.
pub(crate) mod builtins {
    /// Move the directory later commands run in (04.101).
    pub(crate) const CHDIR: &[&str] = &["cd", "pushd"];
    /// Leaves the directory unknown (04.101).
    pub(crate) const POPD: &str = "popd";
    /// Runs its arguments as a command line (04.99).
    pub(crate) const EVAL: &str = "eval";
    /// Prints its arguments: piped into a shell, they are a script (04.99).
    pub(crate) const ECHO: &str = "echo";
    /// Set variables for later commands (`export NAME=value`).
    pub(crate) const DECLARE: &[&str] = &["export", "declare", "typeset", "readonly", "local"];
    /// An option that runs the words after it up to `;` or `+` (`find -exec`, 04.99).
    pub(crate) const EXEC_OPTIONS: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];
    /// What ends an [`EXEC_OPTIONS`] command.
    pub(crate) const EXEC_END: &[&str] = &[";", "+"];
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
        Word {
            text: text.into(),
            ..Word::default()
        }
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
    /// Whether it writes a file (not a descriptor copy such as `2>&1`).
    pub fn writes_file(&self) -> bool {
        let op = self.op.trim_start_matches(|c: char| c.is_ascii_digit());
        matches!(op, ">" | ">>" | ">|" | "&>" | "&>>" | "<>")
            || (op == ">&"
                && !self
                    .target
                    .text
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-'))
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

/// One simple command.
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
    /// Where it runs.
    pub dir: Dir,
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

    /// The command names at its positions, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.positions.iter().map(|&i| self.name_at(i))
    }

    /// The words from `i` on, joined by spaces; a word holding whitespace is shown between single quotes.
    pub fn text_from(&self, i: usize) -> String {
        let mut out = String::new();
        for w in self.words.iter().skip(i) {
            if !out.is_empty() {
                out.push(' ');
            }
            if w.text.is_empty() || w.text.contains(char::is_whitespace) {
                out.push('\'');
                out.push_str(&w.text);
                out.push('\'');
            } else {
                out.push_str(&w.text);
            }
        }
        out
    }
}

/// How the line was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// By the shell grammar.
    Grammar,
    /// tree-sitter found a syntax error somewhere: (part of) the line was split by the plain tokenizer (04.108).
    Tokenizer,
}

/// Where a line starts running.
#[derive(Debug, Clone)]
pub struct Start {
    /// The directory it runs in (absolute).
    pub cwd: PathBuf,
    /// `~` and `$HOME`; `None`: a `cd ~` cannot be followed.
    pub home: Option<PathBuf>,
}

/// A command line, parsed.
#[derive(Debug, Clone)]
pub struct Line {
    /// The line as written.
    pub text: String,
    /// The simple commands it runs, in the order they appear.
    pub commands: Vec<SimpleCommand>,
    /// How it was read.
    pub reading: Reading,
    /// `NAME=value` assignments that are statements of their own (`N=npx; $N cowsay`).
    pub variables: Vec<(String, String)>,
}

impl Line {
    /// Parses `text` run from `start`, reading commands through `models`. Never fails (04.108).
    pub fn parse(text: &str, models: &CommandModels, start: &Start) -> Line {
        walk::parse(text, models, start)
    }

    /// The command after `stage` in its pipeline.
    pub fn next_stage(&self, stage: Stage) -> Option<&SimpleCommand> {
        self.commands.iter().find(|c| {
            c.stage
                == Some(Stage {
                    pipeline: stage.pipeline,
                    index: stage.index + 1,
                })
        })
    }

    /// The value of a variable assigned as a statement, the last assignment winning.
    pub fn variable(&self, name: &str) -> Option<&str> {
        self.variables
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// The directory after `cd <target>` from `base` (04.101): a target with an expansion other than `$HOME`, a glob,
/// a backtick or `-` leaves it unknown.
pub fn chdir(base: &Dir, target: &Word, home: Option<&Path>) -> Dir {
    let Dir::Known(base) = base else {
        return Dir::Unknown;
    };
    let s = target.text.as_str();
    if target.dynamic && !(s.starts_with("$HOME") || s.starts_with("${HOME}")) {
        return Dir::Unknown;
    }
    if s == "-" || s.contains(['*', '?', '`']) {
        return Dir::Unknown;
    }
    let home_rest = if s.is_empty() || s == "~" || s == "$HOME" || s == "${HOME}" {
        Some("")
    } else {
        s.strip_prefix("~/")
            .or_else(|| s.strip_prefix("$HOME/"))
            .or_else(|| s.strip_prefix("${HOME}/"))
    };
    if s.contains('$') && home_rest.is_none() {
        return Dir::Unknown;
    }
    let p = match home_rest {
        Some(rest) => match home {
            Some(h) => h.join(rest),
            None => return Dir::Unknown,
        },
        None if s.starts_with('/') => PathBuf::from(s),
        None => base.join(s),
    };
    Dir::Known(normalize(&p))
}

/// `p` without `.` and `..` components, lexically, as the shell's `cd` does; always absolute.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::from("/");
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(x) => out.push(x),
            _ => {}
        }
    }
    out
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

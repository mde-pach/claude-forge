//! A command at a command position, read through its model (spec 04.102–04.107): its options before the
//! subcommand (some move the directory it runs in), its subcommand, and what that does.

use forge_core::relpath::name_of;
use std::path::Path;

use super::args::{self, Arg, Opt, Vocabulary};
use super::{Dir, Word, chdir, is_option};
use crate::model::{Command, CommandModels, Does, Downloads, Operands, OptionKind, Options, Stdin, Subcommand};
use crate::touch::Touch;

/// The command at one position, read through its model.
#[derive(Debug, Clone)]
pub struct Call<'a> {
    /// Its model.
    pub model: &'a Command,
    /// Its name as written (the word's basename).
    pub name: String,
    /// Its position in the words.
    pub at: usize,
    /// Its subcommand, by index in the model's.
    pub sub: Option<usize>,
    /// The command and its subcommand as written (`npm ci`, `yarn`).
    pub typed: String,
    /// The first word after the subcommand; without one, after the command's own options.
    pub rest: usize,
    /// The options before the subcommand.
    pub(crate) pre: Vec<Opt<'a>>,
    /// Whether it is alone: no word after it, and only options its model lists.
    pub alone: bool,
}

impl<'a> Call<'a> {
    /// The command at `at` of `words`, run from `dir`, when it has a model.
    pub fn at(models: &'a CommandModels, words: &'a [Word], at: usize) -> Option<Call<'a>> {
        let name = name_of(&words.get(at)?.text).to_owned();
        let model = models.get(&name)?;
        let mut call =
            Call { model, typed: name.clone(), name, at, sub: None, rest: at + 1, pre: Vec::new(), alone: false };
        if model.subcommands.is_empty() {
            return Some(call);
        }
        for arg in args::tokens(words, at + 1, model) {
            let Arg::Opt(o) = arg else { break };
            call.pre.push(o);
            call.rest = o.next;
        }
        let j = call.rest;
        let rest: Vec<&str> = words[j.min(words.len())..].iter().map(|w| w.text.as_str()).collect();
        if let Some((i, n)) = model.subcommand(&rest) {
            call.sub = Some(i);
            call.typed = format!("{} {}", call.typed, rest[..n].join(" "));
            call.rest = j + n;
        } else {
            call.alone = rest.is_empty() && call.pre.iter().all(|o| model.options.lists(o.name));
        }
        Some(call)
    }

    /// Where it runs, `words` being the line's, started in `dir`: its directory options followed, those before its
    /// subcommand and after; past its first operand, only an install's are its own (`uv add x --directory web`), as
    /// another's belong to what it runs.
    pub fn runs_in(&self, words: &[Word], dir: &Dir, home: Option<&Path>) -> Dir {
        let installs = self.does().is_some_and(Does::installs);
        let own = args::tokens(words, self.rest, self.vocabulary());
        let own = own.iter().take_while(|arg| installs || matches!(arg, Arg::Opt(_)));
        let own = own.filter_map(Arg::option).map(|o| (o, self.options()));
        let moves = self.pre.iter().map(|o| (o, &self.model.options)).chain(own);
        let moves = moves.filter(|(o, options)| o.is(options, OptionKind::Dir));
        moves.fold(dir.clone(), |dir, (o, _)| o.value.map_or(Dir::Unknown, |v| chdir(&dir, Some(v), home)))
    }

    /// Its subcommand.
    pub fn subcommand(&self) -> Option<&'a Subcommand> {
        self.sub.and_then(|i| self.model.subcommands.get(i))
    }

    /// What it does: its subcommand's, the command's own (one without subcommands), or what it does alone.
    pub fn does(&self) -> Option<Does> {
        match self.subcommand() {
            Some(s) => s.does,
            None if self.alone || self.model.subcommands.is_empty() => self.model.does,
            None => None,
        }
    }

    /// What it does to the files `args` (its arguments) name but for those it says it writes: it only reads them when
    /// that is what it does and no option makes it write (`sed -i`).
    pub(crate) fn touch(&self, args: &[Arg<'_>]) -> Touch {
        let writes = |arg: &Arg<'_>| match arg {
            Arg::Opt(o) => [OptionKind::Writes, OptionKind::Nested].iter().any(|k| o.is(self.options(), *k)),
            Arg::Positional(_) | Arg::End(_) => false,
        };
        if self.does() == Some(Does::Read) && !args.iter().any(writes) { Touch::Reads } else { Touch::Unknown }
    }

    /// The options of what it does: its subcommand's, else the command's.
    pub fn options(&self) -> &'a Options {
        match self.subcommand() {
            Some(s) => &s.options,
            None => &self.model.options,
        }
    }

    /// How the words after it are read: with its subcommand's options, else the command's.
    pub(crate) fn vocabulary(&self) -> &'a dyn Vocabulary {
        match self.subcommand() {
            Some(s) => &s.options,
            None => self.model,
        }
    }

    /// What the words after its options are.
    pub fn operands(&self) -> &'a Operands {
        match self.subcommand() {
            Some(s) => &s.operands,
            None => &self.model.operands,
        }
    }

    /// What it downloads.
    pub fn downloads(&self) -> Option<&'a Downloads> {
        match self.subcommand() {
            Some(s) => s.downloads.as_ref(),
            None => self.model.downloads.as_ref(),
        }
    }

    /// Whether what it launches is a module, not a package.
    pub fn runs_modules(&self) -> bool {
        matches!(self.downloads(), Some(Downloads::Modules(_)))
    }

    /// What it reads on its input when it is given no program.
    pub fn stdin(&self) -> Option<Stdin> {
        match self.subcommand() {
            Some(s) => s.stdin,
            None => self.model.stdin,
        }
    }

    /// The launcher as findings name it: the command and its subcommand's first name (`npm exec`, `npx`).
    pub fn launcher(&self) -> String {
        match self.subcommand() {
            Some(s) => format!("{} {}", self.name, s.first_name()),
            None => self.name.clone(),
        }
    }

    /// Whether the word where its subcommand would be runs the project's binary of that name (`pnpm vitest`).
    pub fn runs_binary(&self, words: &[Word]) -> bool {
        !self.model.subcommands.is_empty()
            && self.model.operands.command()
            && self.sub.is_none()
            && words.get(self.rest).is_some_and(|w| {
                !is_option(&w.text)
                    && !self.model.subcommands.iter().flat_map(|s| &s.names).any(|n| n.first() == Some(&w.text))
            })
    }
}

/// Where the command a runner runs is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runs {
    /// The word at this index.
    Word(usize),
    /// The value attached to the option word at this index: the word's last bytes, this many.
    Attached(usize, usize),
}

/// The command a runner at `at` runs (04.105): a command or subcommand that runs (`does: run`) or
/// launches (`does: exec`, not a module launcher) the command after its options, or a project binary in a
/// subcommand's place (`operands: [<command>]`).
pub(crate) fn runs_at(models: &CommandModels, words: &[Word], at: usize) -> Option<Runs> {
    let call = Call::at(models, words, at)?;
    match call.does() {
        Some(Does::Run) => command_after(words, &call),
        Some(Does::Exec) if !call.runs_modules() => command_after(words, &call),
        None if call.runs_binary(words) => Some(Runs::Word(call.rest)),
        _ => None,
    }
}

/// The first command the runner `call` runs: past its options, the next word; after `--`, the word after it; a
/// `<command>` option's value. `None` when the program is inline (an `inline-program` option), its operands are a command
/// line (a `shell` option), or it is on its input (`-`, for one that reads a program there).
fn command_after(words: &[Word], call: &Call<'_>) -> Option<Runs> {
    let options = call.options();
    for arg in args::tokens(words, call.rest, call.vocabulary()) {
        match arg {
            Arg::End(i) => return words.get(i + 1).map(|_| Runs::Word(i + 1)),
            Arg::Positional(i) => {
                let on_input = call.stdin() == Some(Stdin::Program) && words[i].text == "-";
                return (!on_input).then_some(Runs::Word(i));
            }
            Arg::Opt(o) if o.is(options, OptionKind::Command) => {
                let last = o.next - 1;
                return o.value.map(|v| match words[last].text == v {
                    true => Runs::Word(last),
                    false => Runs::Attached(last, v.len()),
                });
            }
            Arg::Opt(o) if [OptionKind::InlineProgram, OptionKind::ShellOperands].iter().any(|k| o.is(options, *k)) => {
                return None;
            }
            Arg::Opt(_) => {}
        }
    }
    None
}

/// What a command that may run a program or a command line is given (04.106, 04.107).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Given {
    /// A command line.
    Line(String),
    /// A program: a file, one written inline, a command.
    Program,
    /// Neither: it reads its input, if it reads one.
    Nothing,
}

/// What the words of `call` give it: the first of its options or operands that says. The words that say nothing more
/// (`<value>` operands: the user of `su`) are passed over, and a `-` among them is none of them (`su - bob`).
pub(crate) fn given(words: &[Word], call: &Call<'_>) -> Given {
    let options = call.options();
    let joined = |value: Option<&str>, from: usize| {
        let after = words.get(from..).unwrap_or_default().iter().map(|w| w.text.as_str());
        let texts: Vec<&str> = value.into_iter().chain(after).collect();
        if texts.is_empty() { Given::Nothing } else { Given::Line(texts.join(" ")) }
    };
    let from = if call.sub.is_some() { call.rest } else { call.at + 1 };
    let mut values = call.operands().values();
    let (mut line, mut ended) = (false, false);
    let says = |arg| match arg {
        Arg::Opt(o) if o.is(options, OptionKind::Shell) => {
            // `env -S`: the words after it belong to the line
            let runs_words = call.operands().command() && call.operands().values() == 0;
            Some(joined(o.value, if runs_words { o.next } else { words.len() }))
        }
        Arg::Opt(o) if [OptionKind::InlineProgram, OptionKind::Command].iter().any(|k| o.is(options, *k)) => {
            Some(Given::Program)
        }
        Arg::Opt(o) if o.is(options, OptionKind::Stdin) => Some(Given::Nothing),
        Arg::Opt(o) => {
            line |= o.is(options, OptionKind::ShellOperands);
            values = values.saturating_sub(usize::from(o.is(options, OptionKind::FirstOperand)));
            None
        }
        Arg::End(_) => {
            ended = true;
            None
        }
        Arg::Positional(i) => match words[i].text.as_str() {
            "-" if !ended && values > 0 => None,
            "-" if !ended && !line => Some(Given::Nothing),
            _ if values > 0 => {
                values -= 1;
                None
            }
            _ if line => Some(joined(None, i)),
            _ => Some(Given::Program),
        },
    };
    args::tokens(words, from, call.vocabulary()).into_iter().find_map(says).unwrap_or(Given::Nothing)
}

/// Whether the command at `words[at]` runs what it reads on stdin as its program (04.107): its model has `stdin` and it is
/// given nothing to run. A command with no model is taken to run it.
pub(crate) fn runs_stdin(models: &CommandModels, words: &[Word], at: usize) -> bool {
    Call::at(models, words, at)
        .is_none_or(|call| call.stdin().is_some() && matches!(given(words, &call), Given::Nothing))
}

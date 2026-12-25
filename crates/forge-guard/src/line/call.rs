//! A command at a command position, read through its model (spec 04.102–04.107): its options before the
//! subcommand (some move the directory it runs in), its subcommand, and what that does.

use std::path::Path;

use super::args::{self, Arg, Opt, Vocabulary};
use super::{Dir, Word, basename, chdir, is_option};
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
    /// Whether it is alone: no word after it, and only options its model lists that take no value.
    pub alone: bool,
}

impl<'a> Call<'a> {
    /// The command at `at` of `words`, run from `dir`, when it has a model.
    pub fn at(models: &'a CommandModels, words: &'a [Word], at: usize) -> Option<Call<'a>> {
        let name = basename(&words.get(at)?.text).to_owned();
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
            let flag = |o: &Opt<'_>| model.options.lists(o.name) && !model.options.takes_value(o.name);
            call.alone = rest.is_empty() && call.pre.iter().all(flag);
        }
        Some(call)
    }

    /// Where it runs, started in `dir`: its directory options followed.
    pub fn runs_in(&self, dir: &Dir, home: Option<&Path>) -> Dir {
        let moves = self.pre.iter().filter(|o| o.is(&self.model.options, OptionKind::Dir));
        moves.fold(dir.clone(), |dir, o| o.value.map_or(Dir::Unknown, |v| chdir(&dir, Some(v), home)))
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
            && self.model.operands.before_command().is_some()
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
/// `<command>` option's value. `None` when the program is inline (an `inline-program` option) or on its input (`-`, for one
/// that reads a program there).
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
            Arg::Opt(o) if o.is(options, OptionKind::InlineProgram) => return None,
            Arg::Opt(_) => {}
        }
    }
    None
}

/// Whether the command at `words[at]` runs what it reads on stdin as its program (04.107): one whose model has `stdin`
/// and runs a `<program>`, given no script and no inline program, or told to read it (`-`, a `stdin` option). A
/// command with no model is taken to run it. The options are the command's own, before and after a subcommand that
/// reads its program there too (`bun run -`).
pub(crate) fn runs_stdin(models: &CommandModels, words: &[Word], at: usize) -> bool {
    let Some(model) = words.get(at).and_then(|w| models.get(basename(&w.text))) else {
        return true;
    };
    if model.stdin.is_none() || !model.operands.program() {
        return false;
    }
    let options = &model.options;
    let gives_program = |o: &Opt<'_>| {
        [OptionKind::InlineProgram, OptionKind::Shell, OptionKind::Command].iter().any(|kind| o.is(options, *kind))
    };
    let reads_too = |word: &String| {
        model.subcommands.iter().any(|s| s.stdin.is_some() && s.names.iter().any(|n| n.as_slice() == [word.as_str()]))
    };
    let mut before = false;
    let decided = args::tokens(words, at + 1, model).into_iter().find_map(|arg| match arg {
        // after `--`, the first word is the script
        Arg::End(i) => Some(i + 1 >= words.len()),
        Arg::Positional(i) if words[i].text == "-" => Some(true),
        Arg::Positional(i) if !before && reads_too(&words[i].text) => {
            before = true;
            None
        }
        // a script file (or a subcommand)
        Arg::Positional(_) => Some(false),
        Arg::Opt(o) if gives_program(&o) => Some(false),
        Arg::Opt(o) if o.is(options, OptionKind::Stdin) => Some(true),
        Arg::Opt(_) => None,
    });
    decided.unwrap_or(true)
}

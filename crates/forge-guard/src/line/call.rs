//! A command at a command position, read through its model (spec 04.102–04.107): its options before the
//! subcommand (some move the directory it runs in), its subcommand, and what that does.

use std::path::Path;

use super::args::{self, Arg, Opt};
use super::{Dir, Word, basename, chdir, is_option};
use crate::model::{Command, CommandModels, Does, Exec, OptionClass, Options, Subcommand};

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
    /// Where it runs, its directory options followed.
    pub dir: Dir,
    /// Whether it is alone (no subcommand, only the options its `alone` allows).
    pub alone: bool,
}

impl<'a> Call<'a> {
    /// The command at `at` of `words`, run from `dir`, when it has a model.
    pub fn at(
        models: &'a CommandModels,
        words: &'a [Word],
        at: usize,
        dir: &Dir,
        home: Option<&Path>,
    ) -> Option<Call<'a>> {
        let name = basename(&words.get(at)?.text).to_owned();
        let model = models.get(&name)?;
        let mut call = Call {
            model,
            typed: name.clone(),
            name,
            at,
            sub: None,
            rest: at + 1,
            pre: Vec::new(),
            dir: dir.clone(),
            alone: false,
        };
        if model.subcommands.is_empty() && model.alone.is_none() {
            return Some(call);
        }
        for arg in args::tokens(words, at + 1, &model.options) {
            let Arg::Opt(o) = arg else { break };
            call.pre.push(o);
            if o.is(&model.options, OptionClass::Dir) {
                call.dir = o.value.map_or(Dir::Unknown, |v| chdir(&call.dir, Some(v), home));
            }
            call.rest = o.next;
        }
        let j = call.rest;
        let rest: Vec<&str> = words[j.min(words.len())..].iter().map(|w| w.text.as_str()).collect();
        if let Some((i, n)) = model.subcommand(&rest) {
            call.sub = Some(i);
            call.typed = format!("{} {}", call.typed, rest[..n].join(" "));
            call.rest = j + n;
        } else if let Some(a) = &model.alone
            && rest.is_empty()
            && call.pre.iter().all(|given| a.options.iter().any(|o| o == given.name))
        {
            call.alone = true;
        }
        Some(call)
    }

    /// Its subcommand.
    pub fn subcommand(&self) -> Option<&'a Subcommand> {
        self.sub.and_then(|i| self.model.subcommands.get(i))
    }

    /// What it does: its subcommand's, the command's own (one without subcommands), or what it does alone.
    pub fn does(&self) -> Option<Does> {
        match self.subcommand() {
            Some(s) => s.does,
            None if self.alone => self.model.alone.as_ref().map(|a| a.does),
            None if self.model.subcommands.is_empty() => self.model.does,
            None => None,
        }
    }

    /// Whether it only reads: that is what it does, and no option of it makes it write (`sed -i`).
    pub fn only_reads(&self, words: &[Word]) -> bool {
        self.does() == Some(Does::Read)
            && !args::tokens(words, self.rest, self.options())
                .iter()
                .any(|arg| matches!(arg, Arg::Opt(o) if o.is(self.options(), OptionClass::Writes)))
    }

    /// The options of what it does: its subcommand's, else the command's.
    pub fn options(&self) -> &'a Options {
        match self.subcommand() {
            Some(s) => &s.options,
            None => &self.model.options,
        }
    }

    /// What it launches.
    pub fn exec(&self) -> Option<&'a Exec> {
        match self.subcommand() {
            Some(s) => s.exec.as_ref(),
            None => self.model.exec.as_ref(),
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
        self.model.bins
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
/// subcommand's place (`bins`).
pub(crate) fn runs_at(models: &CommandModels, words: &[Word], at: usize) -> Option<Runs> {
    let call = Call::at(models, words, at, &Dir::Unknown, None)?;
    match call.does() {
        Some(Does::Run) => command_after(words, call.rest, call.options()),
        Some(Does::Exec) if call.exec().is_none_or(|x| x.fetches.is_empty()) => {
            command_after(words, call.rest, call.options())
        }
        None if call.runs_binary(words) => Some(Runs::Word(call.rest)),
        _ => None,
    }
}

/// The first command after `from` that a runner runs: past its options, the next word; after `--`, the word after
/// it; a `module` option's value. `None` when the program is inline (a `program` option, or `-` listed as one).
fn command_after(words: &[Word], from: usize, options: &Options) -> Option<Runs> {
    for arg in args::tokens(words, from, options) {
        match arg {
            Arg::End(i) => return words.get(i + 1).map(|_| Runs::Word(i + 1)),
            Arg::Positional(i) => {
                let program = options.of(OptionClass::Program).contains(&words[i].text);
                return (!program).then_some(Runs::Word(i));
            }
            Arg::Opt(o) if o.is(options, OptionClass::Module) => {
                let last = o.next - 1;
                return o.value.map(|v| match words[last].text == v {
                    true => Runs::Word(last),
                    false => Runs::Attached(last, v.len()),
                });
            }
            Arg::Opt(o) if o.is(options, OptionClass::Program) => return None,
            Arg::Opt(_) => {}
        }
    }
    None
}

/// Whether the command at `words[at]` runs what it reads on stdin as its program (04.107): an interpreter given no
/// script and no inline program, or told to read it (`-`, a `reads` option). A command with no model is taken to
/// run it; one whose model has no `stdin` reads no program.
pub(crate) fn runs_stdin(models: &CommandModels, words: &[Word], at: usize) -> bool {
    let Some(model) = words.get(at).and_then(|w| models.get(basename(&w.text))) else {
        return true;
    };
    let Some(stdin) = &model.stdin else {
        return false;
    };
    let options = &model.options;
    let mut before = false;
    let decided = args::tokens(words, at + 1, options).into_iter().find_map(|arg| match arg {
        // after `--`, the first word is the script
        Arg::End(i) => Some(i + 1 >= words.len()),
        Arg::Positional(i) if words[i].text == "-" => Some(true),
        // a word that may come before the script, once (`bun run -`)
        Arg::Positional(i) if !before && stdin.before.contains(&words[i].text) => {
            before = true;
            None
        }
        // a script file (or a subcommand)
        Arg::Positional(_) => Some(false),
        Arg::Opt(o) if o.is(options, OptionClass::Program) => Some(false),
        Arg::Opt(o) if o.is(options, OptionClass::Reads) => Some(true),
        Arg::Opt(_) => None,
    });
    decided.unwrap_or(true)
}

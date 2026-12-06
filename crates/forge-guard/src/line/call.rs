//! A command at a command position, read through its model (spec 04.102–04.107): its options before the
//! subcommand (some move the directory it runs in), its subcommand, and what that does.

use std::path::Path;

use super::args::{self, Arg};
use super::{Dir, Word, basename, chdir, is_option};
use crate::model::{CommandModel, CommandModels, Does, Exec, ModelTrait, OptionClass, Options, Subcommand};

/// The command at one position, read through its model.
#[derive(Debug, Clone)]
pub struct Call<'m> {
    /// Its model.
    pub model: &'m CommandModel,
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
    /// The indices of the options before the subcommand.
    pub pre: Vec<usize>,
    /// Where it runs, its directory options followed.
    pub dir: Dir,
    /// Whether it is alone (no subcommand, only the options its `alone` allows).
    pub alone: Alone,
}

/// Whether a command is read as its `alone` form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alone {
    /// It is.
    Yes,
    /// It is not.
    No,
}

impl<'m> Call<'m> {
    /// The command at `at` of `words`, run from `dir`, when it has a model.
    pub fn at(
        models: &'m CommandModels,
        words: &[Word],
        at: usize,
        dir: &Dir,
        home: Option<&Path>,
    ) -> Option<Call<'m>> {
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
            alone: Alone::No,
        };
        if model.subcommands.is_empty() && model.alone.is_none() {
            return Some(call);
        }
        for arg in args::tokens(words, at + 1, &model.options) {
            let Arg::Opt(o) = arg else { break };
            call.pre.push(o.at);
            if model.options.is(OptionClass::Dir, o.name) {
                call.dir = o.value.map_or(Dir::Unknown, |v| chdir(&call.dir, &Word::plain(v), home));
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
            && call.pre.iter().all(|&i| a.options.iter().any(|o| o == &words[i].text))
        {
            call.alone = Alone::Yes;
        }
        Some(call)
    }

    /// Its subcommand.
    pub fn subcommand(&self) -> Option<&'m Subcommand> {
        self.sub.and_then(|i| self.model.subcommands.get(i))
    }

    /// What it does: its subcommand's, the command's own (one without subcommands), or what it does alone.
    pub fn does(&self) -> Option<Does> {
        match self.subcommand() {
            Some(s) => s.does,
            None if self.alone == Alone::Yes => self.model.alone.as_ref().map(|a| a.does),
            None if self.model.subcommands.is_empty() => self.model.does,
            None => None,
        }
    }

    /// The options of what it does: its subcommand's, else the command's.
    pub fn options(&self) -> &'m Options {
        match self.subcommand() {
            Some(s) => &s.options,
            None => &self.model.options,
        }
    }

    /// What it launches.
    pub fn exec(&self) -> Option<&'m Exec> {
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
        self.model.has(ModelTrait::Bins)
            && self.sub.is_none()
            && words.get(self.rest).is_some_and(|w| {
                !is_option(&w.text)
                    && !self.model.subcommands.iter().flat_map(|s| &s.names).any(|n| n.first() == Some(&w.text))
            })
    }
}

/// The index of the command a runner at `at` runs (04.105): a command or subcommand that runs (`does: run`) or
/// launches (`does: exec`, not a module launcher) the command after its options, or a project binary in a
/// subcommand's place (`bins`).
pub(crate) fn runs_at(models: &CommandModels, words: &[Word], at: usize) -> Option<usize> {
    let call = Call::at(models, words, at, &Dir::Unknown, None)?;
    match call.does() {
        Some(Does::Run) => command_after(words, call.rest, call.options()),
        Some(Does::Exec) if call.exec().is_none_or(|x| x.fetches.is_empty()) => {
            command_after(words, call.rest, call.options())
        }
        None if call.runs_binary(words) => Some(call.rest),
        _ => None,
    }
}

/// The first command after `from` that a runner runs: past its options, the next word; after `--`, the word after
/// it; a `module` option's value. `None` when the program is inline (a `program` option, or `-` listed as one).
fn command_after(words: &[Word], from: usize, options: &Options) -> Option<usize> {
    for arg in args::tokens(words, from, options) {
        match arg {
            Arg::End(i) => return words.get(i + 1).map(|_| i + 1),
            Arg::Positional(i) => return (!options.is(OptionClass::Program, &words[i].text)).then_some(i),
            Arg::Opt(o) if options.is(OptionClass::Module, o.name) => return o.value.map(|_| o.next - 1),
            Arg::Opt(o) if options.has(OptionClass::Program, &o) => return None,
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
    for arg in args::tokens(words, at + 1, options) {
        match arg {
            // after `--`, the first word is the script
            Arg::End(i) => return i + 1 >= words.len(),
            Arg::Positional(i) if words[i].text == "-" => return true,
            // a word that may come before the script, once (`bun run -`)
            Arg::Positional(i) if !before && stdin.before.contains(&words[i].text) => before = true,
            // a script file (or a subcommand)
            Arg::Positional(_) => return false,
            Arg::Opt(o) if options.has(OptionClass::Program, &o) => return false,
            Arg::Opt(o) if options.has(OptionClass::Reads, &o) => return true,
            Arg::Opt(_) => {}
        }
    }
    true
}

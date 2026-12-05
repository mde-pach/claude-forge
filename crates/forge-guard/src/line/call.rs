//! A command at a command position, read through its model (spec 04.102–04.107): its options before the
//! subcommand (some move the directory it runs in), its subcommand, and what that does.

use std::path::Path;

use super::{Dir, Word, basename, chdir, is_option};
use crate::model::{
    CommandModel, CommandModels, Does, Exec, ModelTrait, OptionClass, Options, Subcommand,
};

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
        let dirs = model.options.of(OptionClass::Dir);
        let mut j = at + 1;
        while let Some(o) = words.get(j).map(|w| w.text.as_str()) {
            if !is_option(o) {
                break;
            }
            call.pre.push(j);
            if dirs.iter().any(|d| d == o) {
                call.dir = match words.get(j + 1) {
                    Some(x) => chdir(&call.dir, x, home),
                    None => Dir::Unknown,
                };
            } else if let Some(v) = dirs
                .iter()
                .filter(|d| d.starts_with("--"))
                .find_map(|d| o.strip_prefix(d.as_str())?.strip_prefix('='))
            {
                call.dir = chdir(&call.dir, &Word::plain(v), home);
            }
            j += if model.options.takes_value(o) { 2 } else { 1 };
        }
        call.rest = j;
        let rest: Vec<&str> = words[j.min(words.len())..]
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        if let Some((i, n)) = model.subcommand(&rest) {
            call.sub = Some(i);
            call.typed = format!("{} {}", call.typed, rest[..n].join(" "));
            call.rest = j + n;
        } else if let Some(a) = &model.alone
            && rest.is_empty()
            && call
                .pre
                .iter()
                .all(|&i| a.options.iter().any(|o| o == &words[i].text))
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
                    && !self
                        .model
                        .subcommands
                        .iter()
                        .flat_map(|s| &s.names)
                        .any(|n| n.first() == Some(&w.text))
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

/// The first command after `j` that a runner runs: past its options, the next word; after `--`, the word after
/// it; a `module` option's value. `None` when the program is inline (a `program` option).
fn command_after(words: &[Word], mut j: usize, options: &Options) -> Option<usize> {
    let program = options.of(OptionClass::Program);
    while let Some(o) = words.get(j).map(|w| w.text.as_str()) {
        if o == "--" {
            return words.get(j + 1).map(|_| j + 1);
        }
        if program.iter().any(|p| {
            p == o
                || (p.len() == 2
                    && is_option(p)
                    && !p.starts_with("--")
                    && o.starts_with(p.as_str()))
        }) {
            return None;
        }
        if !is_option(o) {
            return Some(j);
        }
        if options.of(OptionClass::Module).iter().any(|m| m == o) {
            return words.get(j + 1).map(|_| j + 1);
        }
        j += if options.takes_value(o) { 2 } else { 1 };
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
    let Some(s) = &model.stdin else {
        return false;
    };
    let has = |list: &[String], o: &str| list.iter().any(|x| x == o);
    let mut rest = words[at + 1..].iter().map(|w| w.text.as_str()).peekable();
    let mut before = false;
    while let Some(w) = rest.next() {
        if w == "-" {
            return true;
        }
        // after `--`, the first word is the script
        if w == "--" {
            return rest.peek().is_none();
        }
        if w.starts_with("--") {
            let o = w.split_once('=').map_or(w, |(o, _)| o);
            if has(&s.program, o) {
                return false;
            }
            if has(&s.reads, o) {
                return true;
            }
            if has(&s.value, w) {
                rest.next();
            }
            continue;
        }
        let short = w
            .strip_prefix('-')
            .or_else(|| w.strip_prefix('+').filter(|_| s.short.plus))
            .filter(|l| !l.is_empty());
        if let Some(letters) = short {
            if has(&s.value, w) {
                rest.next();
                continue;
            }
            let sign = &w[..1];
            let opts: Vec<String> = if s.short.clusters {
                letters.chars().map(|c| format!("{sign}{c}")).collect()
            } else {
                letters
                    .chars()
                    .next()
                    .map(|c| format!("{sign}{c}"))
                    .into_iter()
                    .collect()
            };
            if opts.iter().any(|o| has(&s.program, o)) {
                return false;
            }
            if opts.iter().any(|o| has(&s.reads, o)) {
                return true;
            }
            continue;
        }
        // a word that may come before the script, once (`bun run -`)
        if !before && has(&s.before, w) {
            before = true;
            continue;
        }
        // a script file (or a subcommand)
        return false;
    }
    true
}

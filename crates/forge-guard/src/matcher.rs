//! A command a policy tells (spec 04.110, Formats "Commands") held against a parsed line: it holds when everything it
//! gives holds at one command position.

use forge_core::relpath::name_of;
use forge_packs::model::command_pattern::{CommandMatcher, OptionPattern, PipesTo, WordPattern};
use forge_packs::model::values::Pattern;

use crate::line::args::{self, Arg, Opt, Vocabulary};
use crate::line::{Call, Line, SimpleCommand, builtins, call};
use crate::model::{Command, CommandModels, Options};

/// Whether `m` holds for `cmd`, a command of `line`.
pub(crate) fn holds(m: &CommandMatcher, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> bool {
    if !(is_set(m, cmd, line) && writes(m, cmd) && pipes(m, cmd, line, models)) {
        return false;
    }
    let Some(name) = &m.name else {
        return match cmd.effective() {
            Some(e) => holds_at(m, &m.words, cmd, e, models),
            // a bare assignment
            None => !needs_command(m),
        };
    };
    let mut called = cmd.positions.iter().enumerate();
    called.any(|(k, &p)| {
        if !names(name, cmd.name_at(p), models) {
            return false;
        }
        match m.words.split_first() {
            // `sudo pip install`: after a wrapper comes the command it runs, whatever stands between
            Some((run, words)) if wraps(models, cmd.name_at(p)) => (cmd.positions[k + 1..].iter())
                .any(|&q| names(run, cmd.name_at(q), models) && holds_at(m, words, cmd, q, models)),
            _ => holds_at(m, &m.words, cmd, p, models),
        }
    })
}

/// Whether one of the variables `m` gives is set for `cmd`: on it, or as a statement of the line (`export HUSKY=0 && git
/// commit`); when `m` names no command, by `cmd` itself.
fn is_set(m: &CommandMatcher, cmd: &SimpleCommand, line: &Line) -> bool {
    m.sets.is_empty()
        || sets_one(m, &cmd.assigns)
        || exports_one(m, cmd)
        || m.name.is_some()
            && line.commands.iter().any(|c| (c.positions.is_empty() && sets_one(m, &c.assigns)) || exports_one(m, c))
}

/// Whether one of `assigned` is a variable `m` gives, set to a value it gives.
fn sets_one(m: &CommandMatcher, assigned: &[(String, String)]) -> bool {
    assigned.iter().any(|(name, value)| m.sets.iter().any(|(n, v)| n == name && v.matches(value)))
}

/// `export NAME=…` (or another declaration builtin) of one of the variables.
fn exports_one(m: &CommandMatcher, cmd: &SimpleCommand) -> bool {
    let Some(e) = cmd.effective().filter(|&e| builtins::DECLARE.contains(&cmd.name_at(e))) else {
        return false;
    };
    let words = cmd.words[e + 1..].iter().filter_map(|w| w.text.split_once('='));
    let assigned: Vec<_> = words.map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    sets_one(m, &assigned)
}

fn writes(m: &CommandMatcher, cmd: &SimpleCommand) -> bool {
    m.writes.as_ref().is_none_or(|file| cmd.redirects.iter().any(|r| r.writes_file() && file.matches(&r.target.text)))
}

fn pipes(m: &CommandMatcher, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> bool {
    let Some(into) = &m.pipes_to else { return true };
    let Some(next) = cmd.stage.and_then(|s| line.next_stage(s)) else { return false };
    match into {
        PipesTo::Anything => true,
        PipesTo::Runner(runner) => next
            .positions
            .iter()
            .any(|&i| names(runner, next.name_at(i), models) && call::runs_stdin(models, &next.words, i)),
    }
}

/// Whether `m` says something of the command's words.
fn needs_command(m: &CommandMatcher) -> bool {
    let keys = [&m.word, &m.word_or_stdin, &m.last_word];
    keys.into_iter().any(Option::is_some)
        || !(m.words.is_empty() && m.options.is_empty() && m.without.is_empty() && m.later.is_none())
}

/// Whether the command at `p` has the options and words `m` gives, `words` being its first ones.
fn holds_at(m: &CommandMatcher, words: &[WordPattern], cmd: &SimpleCommand, p: usize, models: &CommandModels) -> bool {
    let word = |re: &Pattern| cmd.words[p + 1..].iter().any(|w| re.is_match(&w.text));
    let fed = |re: &Pattern| cmd.input.as_deref().is_some_and(|input| re.is_match(input));
    m.word.as_ref().is_none_or(word)
        && m.word_or_stdin.as_ref().is_none_or(|re| word(re) || fed(re))
        && args_hold(m, words, cmd, p, models)
}

fn args_hold(m: &CommandMatcher, words: &[WordPattern], cmd: &SimpleCommand, p: usize, models: &CommandModels) -> bool {
    let model = models.get(name_of(&cmd.words[p].text));
    let called = Call::at(models, &cmd.words, p);
    let sub = called.as_ref().and_then(Call::subcommand);
    let split = called.as_ref().filter(|_| sub.is_some()).map_or(cmd.words.len(), |c| c.rest);
    let mut read = args::tokens(&cmd.words[..split], p + 1, &Read { model, sub: None, matcher: m });
    let after = Read { model, sub: sub.map(|s| &s.options), matcher: m };
    read.extend(args::tokens(&cmd.words, split, &after));
    let options: Vec<&Opt<'_>> = read.iter().filter_map(|a| if let Arg::Opt(o) = a { Some(o) } else { None }).collect();
    let given = |wanted: &OptionPattern| {
        options.iter().any(|o| {
            o.gives(&wanted.name)
                && wanted.value.as_ref().is_none_or(|value| o.value.is_some_and(|given| value.matches(given)))
        })
    };
    let position = |a: &Arg<'_>| if let Arg::Positional(i) = a { Some(cmd.words[*i].text.as_str()) } else { None };
    let positionals: Vec<&str> = read.iter().filter_map(position).collect();
    let Some((first, later)) = positionals.split_at_checked(words.len()) else { return false };
    [
        words.iter().zip(first).all(|(word, text)| word.matches(text)),
        m.later.as_ref().is_none_or(|word| later.iter().any(|text| word.matches(text))),
        m.last_word.as_ref().is_none_or(|re| positionals.last().is_some_and(|text| re.is_match(text))),
        m.options.iter().all(|one_of| one_of.iter().any(given)),
        !m.without.iter().any(given),
    ]
    .into_iter()
    .all(|held| held)
}

/// How a matcher reads a command's words: with its subcommand's options (after it), the command's own, which may stand
/// anywhere (`pnpm config --dir x set …`), and those the matcher gives with a value.
struct Read<'a> {
    model: Option<&'a Command>,
    sub: Option<&'a Options>,
    matcher: &'a CommandMatcher,
}

impl Read<'_> {
    fn valued(&self, name: &str) -> bool {
        self.matcher.options.iter().flatten().chain(&self.matcher.without).any(|o| o.name == name && o.takes_value())
    }
}

impl Vocabulary for Read<'_> {
    fn lists(&self, name: &str) -> bool {
        self.valued(name)
            || self.sub.is_some_and(|options| options.lists(name))
            || self.model.is_some_and(|m| m.lists(name))
    }

    fn takes_value(&self, name: &str) -> bool {
        self.valued(name)
            || match self.sub.filter(|options| options.lists(name)) {
                Some(options) => options.takes_value(name),
                None => self.model.is_some_and(|m| m.takes_value(name)),
            }
    }

    fn plus(&self) -> bool {
        self.sub.is_some_and(Options::plus) || self.model.is_some_and(Command::plus)
    }

    fn clusters(&self) -> bool {
        self.model.is_none_or(Command::clusters)
    }
}

/// Whether the command `name` runs the one after it, and does nothing else (`sudo`, `env`, `nice`).
fn wraps(models: &CommandModels, name: &str) -> bool {
    models.get(name).is_some_and(|m| m.subcommands.is_empty() && m.operands.command())
}

/// Whether `word` names the command `name`: as written, or, for a version of a command, by its name without the
/// version (`python3.12` is `python`, 04.103).
fn names(word: &WordPattern, name: &str, models: &CommandModels) -> bool {
    word.matches(name) || models.versioned_base(name).is_some_and(|base| word.matches(base))
}

//! Command matchers (spec 04.110, Formats "Command matcher fields") held against a parsed line: a matcher holds when
//! every field it gives holds at one command position.

use forge_packs::model::guard::{CommandMatcher, Wild};

use crate::line::args::{Args, Vocabulary};
use crate::line::{Line, SimpleCommand, basename, builtins, call};
use crate::model::{CommandModels, Options};

/// How a command matcher holds on a line.
pub(crate) trait Holds {
    /// The command positions of `cmd` (in `line`) the matcher holds at.
    fn positions(&self, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> Vec<usize>;

    /// Whether the matcher holds for `cmd` at one of its positions.
    fn matches(&self, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> bool {
        !self.positions(cmd, line, models).is_empty()
    }
}

impl Holds for CommandMatcher {
    fn positions(&self, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> Vec<usize> {
        // an assignment for the named command: on it, or set as a statement of the line (`export HUSKY=0 && git
        // commit`); without a name, any command assigning it
        if !self.env_any.is_empty()
            && !assigns_any(self, cmd)
            && (self.names.is_empty() || !line.commands.iter().any(|c| sets_any(self, c)))
        {
            return Vec::new();
        }
        if let Some(re) = &self.redirect_to
            && !cmd.redirects.iter().any(|r| r.writes_file() && re.is_match(&r.target.text))
        {
            return Vec::new();
        }
        if !self.pipe_to.is_empty() {
            let Some(next) = cmd.stage.and_then(|s| line.next_stage(s)) else {
                return Vec::new();
            };
            if !next.positions.iter().any(|&i| {
                self.pipe_to.iter().any(|g| named(g, next.name_at(i), models))
                    && (!self.pipe_runs_stdin || call::runs_stdin(models, &next.words, i))
            }) {
                return Vec::new();
            }
        }
        if self.names.is_empty() {
            return match cmd.effective() {
                Some(e) if holds_at(self, cmd, e, models) => vec![e],
                Some(_) => Vec::new(),
                // a bare assignment
                None if !self.needs_args() && self.arg_regex.is_none() => vec![0],
                None => Vec::new(),
            };
        }
        cmd.positions
            .iter()
            .enumerate()
            .filter(|&(k, &p)| {
                let name = cmd.name_at(p);
                self.names.iter().any(|g| named(g, name, models))
                    && (self.wrapped_by.is_empty()
                        || cmd.positions[..k]
                            .iter()
                            .any(|&w| self.wrapped_by.iter().any(|g| named(g, cmd.name_at(w), models))))
                    && holds_at(self, cmd, p, models)
            })
            .map(|(_, &p)| p)
            .collect()
    }
}

fn assigns_any(m: &CommandMatcher, cmd: &SimpleCommand) -> bool {
    cmd.assigns.iter().any(|(n, v)| m.env_named(n, v)) || exports_any(m, cmd)
}

/// A statement setting one of the variables: `NAME=…` alone, or declared.
fn sets_any(m: &CommandMatcher, cmd: &SimpleCommand) -> bool {
    (cmd.positions.is_empty() && cmd.assigns.iter().any(|(n, v)| m.env_named(n, v))) || exports_any(m, cmd)
}

/// `export NAME=…` (or another declaration builtin) of one of the variables.
fn exports_any(m: &CommandMatcher, cmd: &SimpleCommand) -> bool {
    let Some(e) = cmd.effective() else {
        return false;
    };
    builtins::DECLARE.contains(&cmd.name_at(e))
        && cmd.words[e + 1..].iter().any(|w| w.text.split_once('=').is_some_and(|(n, v)| m.env_named(n, v)))
}

fn holds_at(m: &CommandMatcher, cmd: &SimpleCommand, p: usize, models: &CommandModels) -> bool {
    let rest = &cmd.words[p + 1..];
    let args_hold = !m.needs_args() || {
        let vocab = Read { model: models.get(basename(&cmd.words[p].text)).map(|x| &x.options), matcher: m };
        args_hold(m, &Args::read(rest, &vocab))
    };
    let input = cmd.input.as_deref().filter(|_| m.stdin);
    args_hold
        && m.arg_regex
            .as_ref()
            .is_none_or(|re| rest.iter().any(|w| re.is_match(&w.text)) || input.is_some_and(|i| re.is_match(i)))
}

/// Whether a command's arguments, read with the matcher's vocabulary, meet its argument conditions.
fn args_hold(m: &CommandMatcher, args: &Args<'_>) -> bool {
    let pos = &args.positionals;
    let after_sub = &pos[m.sub.len().min(pos.len())..];
    [
        m.sub.iter().enumerate().all(|(i, alts)| pos.get(i).is_some_and(|a| alts.matches(a))),
        m.args_any.is_empty() || after_sub.iter().any(|a| m.args_any.iter().any(|g| g.matches(a))),
        m.last_arg.as_ref().is_none_or(|re| pos.last().is_some_and(|a| re.is_match(a))),
        m.flags_any.is_empty() || m.flags_any.iter().any(|f| args.has(f)),
        m.flags_all.iter().all(|f| f.split('|').any(|alt| args.has(alt))),
        m.option_values.is_empty()
            || m.option_values.iter().any(|(names, re)| {
                args.options.iter().any(|o| names.iter().any(|n| o.gives(n)) && o.value.is_some_and(|v| re.is_match(v)))
            }),
        !m.flags_none.iter().any(|f| args.has(f)),
    ]
    .into_iter()
    .all(|held| held)
}

/// How a matcher reads a command's words: its model's vocabulary, and the options whose value it matches take one.
struct Read<'a> {
    model: Option<&'a Options>,
    matcher: &'a CommandMatcher,
}

impl Vocabulary for Read<'_> {
    fn lists(&self, name: &str) -> bool {
        self.model.is_some_and(|m| m.lists(name)) || self.matcher.value_flags.iter().any(|x| x == name)
    }

    fn takes_value(&self, name: &str) -> bool {
        self.model.is_some_and(|m| m.takes_value(name)) || self.matcher.value_flags.iter().any(|x| x == name)
    }

    fn plus(&self) -> bool {
        self.model.is_some_and(Options::plus)
    }

    fn clusters(&self) -> bool {
        self.model.is_none_or(Options::clusters)
    }
}

/// Whether the command name pattern `g` names the command `name`: as written, or, for a versioned command, by its
/// name without the version (`python3.12` is `python`, 04.103).
fn named(g: &Wild, name: &str, models: &CommandModels) -> bool {
    g.matches(name) || models.versioned_base(name).is_some_and(|b| g.matches(b))
}

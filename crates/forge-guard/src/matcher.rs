//! Command matchers (spec 04.110, Formats "Command matcher fields"): a simple command, by its structure. A matcher
//! holds when every field it gives holds at one command position; names and values are matched whole with `*`
//! wildcards; an empty matcher holds for any simple command.

use serde::Deserialize;
use serde_json::Value;

use crate::error::Problem;
use crate::line::{Args, Line, SimpleCommand, basename, builtins, call};
use crate::model::CommandModels;

/// A name or value with `*` wildcards, matched whole.
#[derive(Debug, Clone)]
pub(crate) struct Wild(Vec<String>);

impl Wild {
    pub(crate) fn new(s: &str) -> Wild {
        Wild(s.split('*').map(str::to_owned).collect())
    }

    pub(crate) fn matches(&self, s: &str) -> bool {
        let parts = &self.0;
        let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
            return false;
        };
        if parts.len() == 1 {
            return first == s;
        }
        if !s.starts_with(first.as_str()) || s.len() < first.len() + last.len() {
            return false;
        }
        let mut rest = &s[first.len()..];
        for mid in &parts[1..parts.len() - 1] {
            match rest.find(mid.as_str()) {
                Some(i) => rest = &rest[i + mid.len()..],
                None => return false,
            }
        }
        rest.ends_with(last.as_str())
    }
}

/// `(?s)`-prefixed, compiled now: an error names where.
fn regex(at: String, pattern: &str) -> Result<regex::Regex, Problem> {
    regex::Regex::new(&format!("(?s){pattern}")).map_err(|source| Problem::Regex {
        at,
        pattern: pattern.to_owned(),
        source,
    })
}

/// A positional pattern: `*` globs, `|` alternatives (in `sub`), or a `/regex/`.
#[derive(Debug, Clone)]
enum ArgPattern {
    Globs(Vec<Wild>),
    Regex(regex::Regex),
}

impl ArgPattern {
    fn new(at: String, s: &str, alternatives: Alternatives) -> Result<ArgPattern, Problem> {
        if s.len() >= 2 && s.starts_with('/') && s.ends_with('/') {
            return regex(at, &s[1..s.len() - 1]).map(ArgPattern::Regex);
        }
        Ok(ArgPattern::Globs(match alternatives {
            Alternatives::Split => s.split('|').map(Wild::new).collect(),
            Alternatives::Whole => vec![Wild::new(s)],
        }))
    }

    fn matches(&self, a: &str) -> bool {
        match self {
            ArgPattern::Globs(gs) => gs.iter().any(|g| g.matches(a)),
            ArgPattern::Regex(r) => r.is_match(a),
        }
    }
}

#[derive(Clone, Copy)]
enum Alternatives {
    Split,
    Whole,
}

/// What the input fed to a command counts as for `arg_regex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FedInput {
    Ignored,
    Matched,
}

/// What a `pipe_to` command must do with its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipeRuns {
    Anything,
    Stdin,
}

/// A compiled command matcher.
#[derive(Debug, Clone)]
pub struct CommandMatcher {
    names: Vec<Wild>,
    sub: Vec<ArgPattern>,
    args_any: Vec<ArgPattern>,
    last_arg: Option<regex::Regex>,
    flags_any: Vec<String>,
    flags_all: Vec<String>,
    flags_none: Vec<String>,
    value_flags: Vec<String>,
    arg_regex: Option<regex::Regex>,
    fed: FedInput,
    words: Option<regex::Regex>,
    option_values: Vec<(Vec<String>, regex::Regex)>,
    env_any: Vec<(String, Option<Wild>)>,
    wrapped_by: Vec<Wild>,
    pipe_to: Vec<Wild>,
    pipe_runs: PipeRuns,
    redirect_to: Option<regex::Regex>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Wire {
    name: Option<OneOrMany>,
    sub: Vec<String>,
    args_any: Vec<String>,
    last_arg: Option<String>,
    flags_any: Vec<String>,
    flags_all: Vec<String>,
    flags_none: Vec<String>,
    value_flags: Vec<String>,
    arg_regex: Option<String>,
    stdin: bool,
    words: Option<String>,
    option_values: Vec<(String, String)>,
    env_any: Vec<String>,
    wrapped_by: Vec<String>,
    pipe_to: Vec<String>,
    pipe_runs_stdin: bool,
    redirect_to: Option<String>,
}

impl CommandMatcher {
    /// Compiles the matcher at JSON pointer `at` (for errors) from its validated JSON.
    pub fn from_json(at: &str, json: &Value) -> Result<CommandMatcher, Problem> {
        // `option_values` is a map whose order matters for nothing; read it as pairs.
        let mut json = json.clone();
        if let Some(Value::Object(m)) = json.get_mut("option_values").map(Value::take) {
            let pairs: Vec<Value> = m
                .into_iter()
                .map(|(k, v)| Value::Array(vec![Value::String(k), v]))
                .collect();
            if let Some(obj) = json.as_object_mut() {
                obj.insert("option_values".into(), Value::Array(pairs));
            }
        }
        let w = Wire::deserialize(&json).map_err(|source| Problem::Shape {
            at: at.to_owned(),
            source,
        })?;
        let at = |field: &str| format!("{at}/{field}");
        let opt =
            |field: &str, s: &Option<String>| s.as_deref().map(|p| regex(at(field), p)).transpose();
        let patterns =
            |field: &str, list: &[String], alt: Alternatives| -> Result<Vec<ArgPattern>, Problem> {
                list.iter()
                    .enumerate()
                    .map(|(i, s)| ArgPattern::new(format!("{}/{i}", at(field)), s, alt))
                    .collect()
            };
        let mut option_values = Vec::new();
        for (k, v) in &w.option_values {
            option_values.push((
                k.split('|').map(str::to_owned).collect(),
                regex(format!("{}/{k}", at("option_values")), v)?,
            ));
        }
        Ok(CommandMatcher {
            names: match &w.name {
                None => Vec::new(),
                Some(OneOrMany::One(n)) => vec![Wild::new(n)],
                Some(OneOrMany::Many(ns)) => ns.iter().map(|n| Wild::new(n)).collect(),
            },
            sub: patterns("sub", &w.sub, Alternatives::Split)?,
            args_any: patterns("args_any", &w.args_any, Alternatives::Whole)?,
            last_arg: opt("last_arg", &w.last_arg)?,
            flags_any: w.flags_any,
            flags_all: w.flags_all,
            flags_none: w.flags_none,
            // an option whose value is matched takes one
            value_flags: w
                .value_flags
                .into_iter()
                .chain(
                    w.option_values
                        .iter()
                        .flat_map(|(k, _)| k.split('|').map(str::to_owned)),
                )
                .collect(),
            arg_regex: opt("arg_regex", &w.arg_regex)?,
            fed: if w.stdin {
                FedInput::Matched
            } else {
                FedInput::Ignored
            },
            words: opt("words", &w.words)?,
            option_values,
            env_any: w
                .env_any
                .iter()
                .map(|e| match e.split_once('=') {
                    Some((n, v)) => (n.to_owned(), Some(Wild::new(v))),
                    None => (e.clone(), None),
                })
                .collect(),
            wrapped_by: w.wrapped_by.iter().map(|s| Wild::new(s)).collect(),
            pipe_to: w.pipe_to.iter().map(|s| Wild::new(s)).collect(),
            pipe_runs: if w.pipe_runs_stdin {
                PipeRuns::Stdin
            } else {
                PipeRuns::Anything
            },
            redirect_to: opt("redirect_to", &w.redirect_to)?,
        })
    }

    fn needs_args(&self) -> bool {
        !self.sub.is_empty()
            || !self.args_any.is_empty()
            || self.last_arg.is_some()
            || !self.flags_any.is_empty()
            || !self.flags_all.is_empty()
            || !self.flags_none.is_empty()
            || !self.option_values.is_empty()
    }

    /// The command positions of `cmd` (in `line`) the matcher holds at.
    pub fn positions(
        &self,
        cmd: &SimpleCommand,
        line: &Line,
        models: &CommandModels,
    ) -> Vec<usize> {
        // an assignment for the named command: on it, or set as a statement of the line (`export HUSKY=0 && git
        // commit`); without a name, any command assigning it
        if !self.env_any.is_empty()
            && !self.assigns_any(cmd)
            && (self.names.is_empty() || !line.commands.iter().any(|c| self.sets_any(c)))
        {
            return Vec::new();
        }
        if let Some(re) = &self.redirect_to
            && !cmd
                .redirects
                .iter()
                .any(|r| r.writes_file() && re.is_match(&r.target.text))
        {
            return Vec::new();
        }
        if !self.pipe_to.is_empty() {
            let Some(next) = cmd.stage.and_then(|s| line.next_stage(s)) else {
                return Vec::new();
            };
            if !next.positions.iter().any(|&i| {
                self.pipe_to.iter().any(|g| named(g, next.name_at(i), models))
                    && (self.pipe_runs == PipeRuns::Anything
                        || call::runs_stdin(models, &next.words, i))
            }) {
                return Vec::new();
            }
        }
        if self.names.is_empty() {
            return match cmd.effective() {
                Some(e) if self.holds_at(cmd, e, models) => vec![e],
                Some(_) => Vec::new(),
                // a bare assignment
                None if !self.needs_args() && self.arg_regex.is_none() && self.words.is_none() => {
                    vec![0]
                }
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
                        || cmd.positions[..k].iter().any(|&w| {
                            self.wrapped_by.iter().any(|g| named(g, cmd.name_at(w), models))
                        }))
                    && self.holds_at(cmd, p, models)
            })
            .map(|(_, &p)| p)
            .collect()
    }

    /// Whether the matcher holds for `cmd` at one of its positions.
    pub fn matches(&self, cmd: &SimpleCommand, line: &Line, models: &CommandModels) -> bool {
        !self.positions(cmd, line, models).is_empty()
    }

    fn env_named(&self, n: &str, v: &str) -> bool {
        self.env_any
            .iter()
            .any(|(e, want)| e == n && want.as_ref().is_none_or(|g| g.matches(v)))
    }

    fn assigns_any(&self, cmd: &SimpleCommand) -> bool {
        cmd.assigns.iter().any(|(n, v)| self.env_named(n, v)) || self.exports_any(cmd)
    }

    /// A statement setting one of the variables: `NAME=…` alone, or declared.
    fn sets_any(&self, cmd: &SimpleCommand) -> bool {
        (cmd.positions.is_empty() && cmd.assigns.iter().any(|(n, v)| self.env_named(n, v)))
            || self.exports_any(cmd)
    }

    /// `export NAME=…` (or another declaration builtin) of one of the variables.
    fn exports_any(&self, cmd: &SimpleCommand) -> bool {
        let Some(e) = cmd.effective() else {
            return false;
        };
        builtins::DECLARE.contains(&cmd.name_at(e))
            && cmd.words[e + 1..].iter().any(|w| {
                w.text
                    .split_once('=')
                    .is_some_and(|(n, v)| self.env_named(n, v))
            })
    }

    fn holds_at(&self, cmd: &SimpleCommand, p: usize, models: &CommandModels) -> bool {
        let rest = &cmd.words[p + 1..];
        if self.needs_args() {
            let model = models.get(basename(&cmd.words[p].text));
            let args = Args::read(rest, |o| {
                model.is_some_and(|m| m.options.takes_value(o))
                    || self.value_flags.iter().any(|x| x == o)
            });
            for (i, alts) in self.sub.iter().enumerate() {
                match args.positionals.get(i) {
                    Some(a) if alts.matches(a) => {}
                    _ => return false,
                }
            }
            let after_sub = &args.positionals[self.sub.len().min(args.positionals.len())..];
            if !self.args_any.is_empty()
                && !after_sub
                    .iter()
                    .any(|a| self.args_any.iter().any(|g| g.matches(a)))
            {
                return false;
            }
            if let Some(re) = &self.last_arg
                && !args.positionals.last().is_some_and(|a| re.is_match(a))
            {
                return false;
            }
            if !self.flags_any.is_empty() && !self.flags_any.iter().any(|f| args.has(f)) {
                return false;
            }
            if !self
                .flags_all
                .iter()
                .all(|f| f.split('|').any(|alt| args.has(alt)))
            {
                return false;
            }
            if !self.option_values.is_empty()
                && !self.option_values.iter().any(|(names, re)| {
                    args.options.iter().any(|(o, v)| {
                        names.iter().any(|n| n == o) && v.is_some_and(|v| re.is_match(v))
                    })
                })
            {
                return false;
            }
            if self.flags_none.iter().any(|f| args.has(f)) {
                return false;
            }
        }
        if let Some(re) = &self.arg_regex
            && !rest.iter().any(|w| re.is_match(&w.text))
            && !(self.fed == FedInput::Matched
                && cmd.input.as_deref().is_some_and(|i| re.is_match(i)))
        {
            return false;
        }
        if let Some(re) = &self.words
            && !re.is_match(&cmd.text_from(p))
        {
            return false;
        }
        true
    }
}

/// Whether the command name pattern `g` names the command `name`: as written, or, for a versioned command, by its
/// name without the version (`python3.12` is `python`, 04.103).
fn named(g: &Wild, name: &str, models: &CommandModels) -> bool {
    g.matches(name) || models.versioned_base(name).is_some_and(|b| g.matches(b))
}

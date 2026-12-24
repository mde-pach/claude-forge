//! What a policy's command guards and behaviours match (spec 04 Formats, "Command matcher fields", "Behaviour
//! fields"): command matchers, call matchers and behaviours, read once with their patterns compiled. How a matcher
//! holds on a parsed command line is the guard's (forge-guard reads lines).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use super::permission::Decision;
use super::values::{FilePatterns, Pattern};
use crate::fields::refused_at;
use crate::issues::ptr;
use crate::wire::{OneOrMany, True};

/// A name or value with `*` wildcards, matched whole.
#[derive(Debug, Clone)]
pub struct Wild(Vec<String>);

impl Wild {
    /// The pattern as written.
    pub fn new(s: &str) -> Wild {
        Wild(s.split('*').map(str::to_owned).collect())
    }

    /// Whether `s` matches it whole.
    pub fn matches(&self, s: &str) -> bool {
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

/// The regular expression of the field at the pointer `at`, where an error is reported.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn regex(at: &str, pattern: &str) -> Result<Pattern, String> {
    Pattern::new(pattern).map_err(|e| refused_at(at, e))
}

/// A positional pattern: `*` globs, `|` alternatives (in `sub`), or a `/regex/`.
#[derive(Debug, Clone)]
pub enum ArgPattern {
    /// Any of these.
    Globs(Vec<Wild>),
    /// A regular expression.
    Regex(Pattern),
}

impl ArgPattern {
    fn new(at: String, s: &str, alternatives: bool) -> Result<ArgPattern, String> {
        if s.len() >= 2 && s.starts_with('/') && s.ends_with('/') {
            return regex(&at, &s[1..s.len() - 1]).map(ArgPattern::Regex);
        }
        Ok(ArgPattern::Globs(if alternatives { s.split('|').map(Wild::new).collect() } else { vec![Wild::new(s)] }))
    }

    /// Whether the argument `a` matches.
    pub fn matches(&self, a: &str) -> bool {
        match self {
            ArgPattern::Globs(gs) => gs.iter().any(|g| g.matches(a)),
            ArgPattern::Regex(r) => r.is_match(a),
        }
    }
}

/// A simple command, by its structure (spec 04.110): every field given must hold at one command position; names and
/// values are matched whole with `*` wildcards; an empty matcher holds for any simple command.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "MatcherFile")]
#[schemars(with = "MatcherFile", rename = "CommandMatcher")]
pub struct CommandMatcher {
    /// The command names; empty: the command at the effective position.
    pub names: Vec<Wild>,
    /// The first positionals, in order.
    pub sub: Vec<ArgPattern>,
    /// One positional after `sub` matches one of these.
    pub args_any: Vec<ArgPattern>,
    /// The last positional.
    pub last_arg: Option<Pattern>,
    /// One of these options is given.
    pub flags_any: Vec<String>,
    /// Each of these (`|` alternatives) is given.
    pub flags_all: Vec<String>,
    /// None of these is given.
    pub flags_none: Vec<String>,
    /// Options that take a value, besides the model's (an option whose value is matched takes one).
    pub value_flags: Vec<String>,
    /// One word after the name matches.
    pub arg_regex: Option<Pattern>,
    /// `arg_regex` may match the input fed to the command instead.
    pub stdin: bool,
    /// An option of these names (`|` alternatives) has a value matching.
    pub option_values: Vec<(Vec<String>, Pattern)>,
    /// One of these variables is set (`NAME` or `NAME=value`).
    pub env_any: Vec<(String, Option<Wild>)>,
    /// A command before it on its line wraps it.
    pub wrapped_by: Vec<Wild>,
    /// It pipes into one of these.
    pub pipe_to: Vec<Wild>,
    /// The `pipe_to` command runs what it reads.
    pub pipe_runs_stdin: bool,
    /// It redirects into a file matching.
    pub redirect_to: Option<Pattern>,
}

impl CommandMatcher {
    /// Whether it reads the command's options and positionals.
    pub fn needs_args(&self) -> bool {
        let conditions = [
            self.sub.len(),
            self.args_any.len(),
            usize::from(self.last_arg.is_some()),
            self.flags_any.len(),
            self.flags_all.len(),
            self.flags_none.len(),
            self.option_values.len(),
        ];
        conditions.iter().any(|&n| n > 0)
    }

    /// Whether setting the variable `n` to `v` is one `env_any` names.
    pub fn env_named(&self, n: &str, v: &str) -> bool {
        self.env_any.iter().any(|(e, want)| e == n && want.as_ref().is_none_or(|g| g.matches(v)))
    }
}

/// A simple command, by its structure; every field given must hold at one command position.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MatcherFile {
    name: Option<OneOrMany<String>>,
    sub: Option<Vec<String>>,
    args_any: Option<Vec<String>>,
    last_arg: Option<String>,
    flags_any: Option<Vec<String>>,
    flags_all: Option<Vec<String>>,
    flags_none: Option<Vec<String>>,
    value_flags: Option<Vec<String>>,
    arg_regex: Option<String>,
    stdin: Option<True>,
    option_values: Option<IndexMap<String, String>>,
    env_any: Option<Vec<String>>,
    wrapped_by: Option<Vec<String>>,
    pipe_to: Option<Vec<String>>,
    pipe_runs_stdin: Option<True>,
    redirect_to: Option<String>,
}

impl TryFrom<MatcherFile> for CommandMatcher {
    type Error = String;

    fn try_from(w: MatcherFile) -> Result<CommandMatcher, String> {
        let opt = |field: &str, s: Option<String>| s.map(|p| regex(&ptr("", field), &p)).transpose();
        let patterns = |field: &str, list: Option<Vec<String>>, alternatives: bool| {
            list.unwrap_or_default()
                .iter()
                .enumerate()
                .map(|(i, s)| ArgPattern::new(format!("/{field}/{i}"), s, alternatives))
                .collect::<Result<Vec<_>, _>>()
        };
        let wild = |list: Option<Vec<String>>| list.unwrap_or_default().iter().map(|s| Wild::new(s)).collect();
        let mut option_values: Vec<(Vec<String>, Pattern)> = Vec::new();
        for (k, v) in w.option_values.unwrap_or_default() {
            option_values.push((k.split('|').map(str::to_owned).collect(), regex(&ptr("/option_values", &k), &v)?));
        }
        Ok(CommandMatcher {
            names: w.name.map(OneOrMany::into_vec).unwrap_or_default().iter().map(|n| Wild::new(n)).collect(),
            sub: patterns("sub", w.sub, true)?,
            args_any: patterns("args_any", w.args_any, false)?,
            last_arg: opt("last_arg", w.last_arg)?,
            flags_any: w.flags_any.unwrap_or_default(),
            flags_all: w.flags_all.unwrap_or_default(),
            flags_none: w.flags_none.unwrap_or_default(),
            // an option whose value is matched takes one
            value_flags: w
                .value_flags
                .unwrap_or_default()
                .into_iter()
                .chain(option_values.iter().flat_map(|(names, _)| names.iter().cloned()))
                .collect(),
            arg_regex: opt("arg_regex", w.arg_regex)?,
            stdin: w.stdin.is_some(),
            option_values,
            env_any: w
                .env_any
                .unwrap_or_default()
                .into_iter()
                .map(|e| match e.split_once('=') {
                    Some((n, v)) => (n.to_owned(), Some(Wild::new(v))),
                    None => (e, None),
                })
                .collect(),
            wrapped_by: wild(w.wrapped_by),
            pipe_to: wild(w.pipe_to),
            pipe_runs_stdin: w.pipe_runs_stdin.is_some(),
            redirect_to: opt("redirect_to", w.redirect_to)?,
        })
    }
}

/// What a call matcher names.
#[derive(Debug, Clone)]
pub enum CallTarget {
    /// A tool, by name with `*` wildcards.
    Tool(Wild),
    /// A shell call running a matching command.
    Command(Box<CommandMatcher>),
}

/// A call matcher: `{tool}` or `{command}`, with optional `files` (spec 04 Formats).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "CallFile")]
#[schemars(with = "CallFile", rename = "CallMatcher")]
pub struct CallMatcher {
    /// What it names.
    pub target: CallTarget,
    /// The files the call names (04.123).
    pub files: Option<FilePatterns>,
    /// What it does to them; `None`: anything.
    pub touch: Option<TouchKind>,
}

/// What a call does to the files a call matcher names (04.123).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TouchKind {
    /// It reads them, or may.
    Read,
    /// It changes them, or may.
    Change,
}

/// `{tool}` or `{command}`, with optional `files` and what the call does to them.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CallFile {
    tool: Option<String>,
    command: Option<CommandMatcher>,
    files: Option<FilePatterns>,
    touch: Option<TouchKind>,
}

impl TryFrom<CallFile> for CallMatcher {
    type Error = String;

    fn try_from(w: CallFile) -> Result<CallMatcher, String> {
        let target = match (w.tool, w.command) {
            (Some(t), None) => CallTarget::Tool(Wild::new(&t)),
            (None, Some(c)) => CallTarget::Command(Box::new(c)),
            _ => return Err("a call matcher gives `tool` or `command`".into()),
        };
        if w.touch.is_some() && w.files.is_none() {
            return Err("`touch` says what the call does to its `files`".into());
        }
        Ok(CallMatcher { target, files: w.files, touch: w.touch })
    }
}

/// One counted kind.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "CountKind")]
pub struct Kind {
    /// Its name, the key of its count.
    #[serde(rename = "kind")]
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub name: String,
    /// The count that decides.
    #[schemars(range(min = 1))]
    pub limit: Option<u32>,
    /// The calls it counts.
    #[schemars(length(min = 1))]
    pub calls: Vec<CallMatcher>,
    /// Where its calls were read in the behaviour (`/behaviour/count/<k>/calls`, or `/behaviour/decides` for the
    /// kind a behaviour without `count` reads its `decides` as).
    #[serde(skip)]
    #[schemars(skip)]
    pub calls_at: String,
}

/// How long a behaviour stays quiet after deciding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quiet {
    /// These many seconds.
    Seconds(u64),
    /// The rest of the session.
    Session,
}

/// A behaviour policy (spec 04.118–04.124): counts of the session's calls per agent, a decision when a count is
/// reached, then a quiet period. A behaviour without `count` is read as one kind counting its `decides` calls with
/// limit 1.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(from = "BehaviourFile")]
#[schemars(with = "BehaviourFile", rename = "Behaviour")]
pub struct Behaviour {
    /// The counted kinds; empty only when the file counts nothing and gives no `decides` (refused at load).
    pub kinds: Vec<Kind>,
    /// The sum of the counts that decides.
    pub total: Option<u32>,
    /// The calls that restart the counts.
    pub reset: Vec<CallMatcher>,
    /// Seconds after the last counted call past which the counts restart.
    pub gap: Option<u64>,
    /// The decision.
    pub decision: Decision,
    /// The counted calls it decides; `None`: any.
    pub decides: Option<Vec<CallMatcher>>,
    /// The reason the agent reads, when the behaviour gives its own.
    pub reason: Option<String>,
    /// How long it stays quiet after deciding; `None`: never.
    pub quiet: Option<Quiet>,
}

impl Behaviour {
    /// Every call matcher's `files`, with its JSON pointer in the behaviour.
    pub fn files(&self) -> impl Iterator<Item = (String, &FilePatterns)> {
        let kinds = self
            .kinds
            .iter()
            .flat_map(|kind| kind.calls.iter().enumerate().map(|(i, m)| (format!("{}/{i}/files", kind.calls_at), m)));
        let reset = self.reset.iter().enumerate().map(|(i, m)| (format!("/behaviour/reset/{i}/files"), m));
        let decides =
            self.decides.iter().flatten().enumerate().map(|(i, m)| (format!("/behaviour/decides/{i}/files"), m));
        kinds.chain(reset).chain(decides).filter_map(|(at, m)| Some((at, m.files.as_ref()?)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BehaviourFile {
    count: Option<Vec<Kind>>,
    #[schemars(range(min = 1))]
    total: Option<u32>,
    reset: Option<Vec<CallMatcher>>,
    #[schemars(range(min = 1))]
    gap: Option<u64>,
    decision: Decision,
    decides: Option<Vec<CallMatcher>>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    reason: Option<String>,
    quiet: Option<QuietFile>,
}

/// Seconds, or `session`.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Quiet")]
enum QuietFile {
    Seconds(u64),
    Session(QuietSession),
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum QuietSession {
    Session,
}

impl From<BehaviourFile> for Behaviour {
    fn from(w: BehaviourFile) -> Behaviour {
        let (kinds, decides) = match (w.count.filter(|k| !k.is_empty()), w.decides) {
            (Some(kinds), decides) => {
                let at = |(k, kind): (usize, Kind)| Kind { calls_at: format!("/behaviour/count/{k}/calls"), ..kind };
                (kinds.into_iter().enumerate().map(at).collect(), decides)
            }
            (None, Some(calls)) => {
                let calls_at = "/behaviour/decides".to_owned();
                (vec![Kind { name: "decides".into(), limit: Some(1), calls, calls_at }], None)
            }
            (None, None) => (Vec::new(), None),
        };
        Behaviour {
            kinds,
            total: w.total,
            reset: w.reset.unwrap_or_default(),
            gap: w.gap,
            decision: w.decision,
            decides,
            reason: w.reason,
            quiet: w.quiet.map(|q| match q {
                QuietFile::Seconds(s) => Quiet::Seconds(s),
                QuietFile::Session(QuietSession::Session) => Quiet::Session,
            }),
        }
    }
}

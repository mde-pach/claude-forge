//! Behaviour policies (spec 04.118–04.124): counts of the session's calls per agent, a decision when a count is
//! reached, then a quiet period.
//!
//! No storage here: the caller hands over the agent's [`BehaviourState`] of a policy (only for a call the policy
//! counts, resets or decides, 09.47) and records the state the decision returns.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, GlobList};
use forge_core::ids::RoleName;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::Context;
use crate::error::Problem;
use crate::line::{Line, SimpleCommand};
use crate::matcher::{CommandMatcher, Wild};
use crate::model::CommandModels;
use crate::permission::FileTool;

/// A moment, in milliseconds since the Unix epoch (from the caller's clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Moment(pub u64);

impl Moment {
    /// `seconds` later.
    pub fn after(self, seconds: u64) -> Moment {
        Moment(self.0.saturating_add(seconds.saturating_mul(1000)))
    }
}

/// Until when a behaviour lets calls through after deciding one (04.122).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QuietUntil {
    /// Not quiet.
    #[default]
    No,
    /// Until this moment.
    Moment(Moment),
    /// For the rest of the session.
    Session,
}

/// What a session keeps for one behaviour policy and one agent (09 "behaviour counts").
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BehaviourState {
    /// The calls of each kind counted since the counts last restarted.
    pub counts: BTreeMap<String, u32>,
    /// When the last counted call was made.
    pub last: Option<Moment>,
    /// The quiet period.
    pub quiet: QuietUntil,
}

impl BehaviourState {
    fn is_quiet(&self, now: Moment) -> bool {
        match self.quiet {
            QuietUntil::No => false,
            QuietUntil::Moment(m) => now < m,
            QuietUntil::Session => true,
        }
    }
}

/// A tool call, as the policies see it.
#[derive(Debug, Clone)]
pub struct ToolCall<'a> {
    /// The tool's name, as Claude Code gives it.
    pub tool: &'a str,
    /// What it does.
    pub act: Act<'a>,
}

impl ToolCall<'_> {
    /// Claude Code's shell tool.
    pub const SHELL: &'static str = "Bash";
    /// The input key holding the shell tool's command line.
    pub const COMMAND_KEY: &'static str = "command";
    /// The input keys naming a file tool's file (`Read`, `Edit`, `Write`, the notebook tools), then the path a search
    /// tool searches (`Grep`, `Glob`): resolution 158, the one place these keys are written.
    pub const PATH_KEYS: [&'static str; 3] = ["file_path", "notebook_path", "path"];

    /// The command line of a shell call's input.
    pub fn command(input: &serde_json::Value) -> Option<&str> {
        input.get(Self::COMMAND_KEY).and_then(serde_json::Value::as_str)
    }

    /// The paths a file tool's input names, in key order.
    pub fn paths(input: &serde_json::Value) -> Vec<&str> {
        Self::PATH_KEYS.iter().filter_map(|k| input.get(*k).and_then(serde_json::Value::as_str)).collect()
    }
}

/// What a tool call does.
#[derive(Debug, Clone)]
pub enum Act<'a> {
    /// Runs a command line (Bash), parsed.
    Command(&'a Line),
    /// Reads or edits files: a file tool, or a tool server's read or edit (04.97), with the paths as written.
    Files(FileTool, Vec<&'a str>),
    /// Anything else.
    Other,
}

/// The files part of a call matcher: globs and roles (04.123).
#[derive(Debug, Clone)]
struct Files {
    globs: GlobList,
    roles: Vec<RoleName>,
}

impl Files {
    fn new(at: &str, list: &[String]) -> Result<Files, Problem> {
        let mut globs = Vec::new();
        let mut roles = Vec::new();
        for (i, f) in list.iter().enumerate() {
            match f.strip_prefix('@') {
                Some(r) => roles.push(RoleName::parse(r).map_err(|e| Problem::Role {
                    at: format!("{at}/{i}"),
                    message: e.to_string(),
                })?),
                None => globs.push(f.as_str()),
            }
        }
        let globs = GlobList::new(&globs, Dialect::SCOPE).map_err(|source| Problem::Glob {
            at: at.to_owned(),
            source,
        })?;
        Ok(Files { globs, roles })
    }

    /// Whether the file `written` (as the call names it) matches.
    fn matches(&self, written: &str, ctx: &Context<'_>) -> bool {
        let abs = ctx.absolute(written);
        let rel = forge_core::relpath::relative_to(ctx.root, &abs);
        let shown = rel.as_deref().unwrap_or(written);
        self.globs.is_match(shown)
            || rel
                .as_deref()
                .is_some_and(|r| self.roles.iter().any(|role| ctx.world.has_role(r, role)))
    }

    /// Made only of roles holding no file here: it matches nothing (04.123).
    fn inert(&self, ctx: &Context<'_>) -> bool {
        self.globs.is_empty() && self.roles.iter().all(|r| ctx.world.role_is_empty(r))
    }
}

/// What a call matcher names.
#[derive(Debug, Clone)]
enum CallTarget {
    Tool(Wild),
    Command(Box<CommandMatcher>),
}

/// A call matcher: `{tool}` or `{command}`, with optional `files` (spec 04 Formats).
#[derive(Debug, Clone)]
pub(crate) struct CallMatcher {
    target: CallTarget,
    files: Option<Files>,
}

#[derive(Debug, Deserialize)]
struct CallWire {
    tool: Option<String>,
    command: Option<Value>,
    files: Option<Vec<String>>,
}

impl CallMatcher {
    fn from_json(at: &str, json: &Value) -> Result<CallMatcher, Problem> {
        let w = CallWire::deserialize(json).map_err(|source| Problem::Shape {
            at: at.to_owned(),
            source,
        })?;
        let target = match (w.tool, w.command) {
            (Some(t), None) => CallTarget::Tool(Wild::new(&t)),
            (None, Some(c)) => CallTarget::Command(Box::new(CommandMatcher::from_json(
                &format!("{at}/command"),
                &c,
            )?)),
            _ => {
                return Err(Problem::Shape {
                    at: at.to_owned(),
                    source: serde::de::Error::custom("a call matcher gives `tool` or `command`"),
                });
            }
        };
        let files = w
            .files
            .map(|f| Files::new(&format!("{at}/files"), &f))
            .transpose()?;
        Ok(CallMatcher { target, files })
    }

    fn matches(&self, call: &ToolCall<'_>, ctx: &Context<'_>, models: &CommandModels) -> bool {
        if self.files.as_ref().is_some_and(|f| f.inert(ctx)) {
            return false;
        }
        match &self.target {
            CallTarget::Tool(t) => {
                t.matches(call.tool)
                    && self.files.as_ref().is_none_or(|f| match &call.act {
                        Act::Files(_, paths) => paths.iter().any(|p| f.matches(p, ctx)),
                        Act::Command(_) | Act::Other => false,
                    })
            }
            CallTarget::Command(m) => {
                let Act::Command(line) = &call.act else {
                    return false;
                };
                line.commands.iter().any(|c| {
                    let positions = m.positions(c, line, models);
                    !positions.is_empty()
                        && self.files.as_ref().is_none_or(|f| names_file(c, f, ctx))
                })
            }
        }
    }
}

/// Whether a word of `cmd` that is not a command name matches `files`.
fn names_file(cmd: &SimpleCommand, files: &Files, ctx: &Context<'_>) -> bool {
    cmd.words
        .iter()
        .enumerate()
        .any(|(i, w)| !cmd.positions.contains(&i) && files.matches(&w.text, ctx))
}

fn matchers(at: &str, json: Option<&Value>) -> Result<Vec<CallMatcher>, Problem> {
    let Some(Value::Array(list)) = json else {
        return Ok(Vec::new());
    };
    list.iter()
        .enumerate()
        .map(|(i, v)| CallMatcher::from_json(&format!("{at}/{i}"), v))
        .collect()
}

/// One counted kind.
#[derive(Debug, Clone)]
struct Kind {
    name: String,
    limit: Option<u32>,
    calls: Vec<CallMatcher>,
}

/// Which counted calls a behaviour decides.
#[derive(Debug, Clone)]
enum Decides {
    /// Any counted call (the default with `count`).
    AnyCounted,
    /// The calls matching these.
    Calls(Vec<CallMatcher>),
}

/// How long a behaviour stays quiet after deciding.
#[derive(Debug, Clone, Copy)]
enum QuietFor {
    Never,
    Seconds(u64),
    Session,
}

/// A behaviour, compiled.
#[derive(Debug, Clone)]
pub(crate) struct Behaviour {
    kinds: Vec<Kind>,
    total: Option<u32>,
    reset: Vec<CallMatcher>,
    gap: Option<u64>,
    decides: Decides,
    /// The reason the agent reads, when the behaviour gives its own.
    pub(crate) reason: Option<String>,
    quiet: QuietFor,
}

#[derive(Debug, Deserialize)]
struct KindWire {
    kind: String,
    limit: Option<u32>,
}

impl Behaviour {
    /// Compiles a behaviour's validated JSON (spec 04 Formats, "Behaviour fields").
    pub(crate) fn from_json(json: &Value) -> Result<Behaviour, Problem> {
        let mut kinds = Vec::new();
        if let Some(Value::Array(list)) = json.get("count") {
            for (i, k) in list.iter().enumerate() {
                let at = format!("/behaviour/count/{i}");
                let w = KindWire::deserialize(k).map_err(|source| Problem::Shape {
                    at: at.clone(),
                    source,
                })?;
                kinds.push(Kind {
                    name: w.kind,
                    limit: w.limit,
                    calls: matchers(&format!("{at}/calls"), k.get("calls"))?,
                });
            }
        }
        let number = |key: &str| json.get(key).and_then(Value::as_u64);
        let decides = match json.get("decides") {
            Some(v) => Decides::Calls(matchers("/behaviour/decides", Some(v))?),
            None if kinds.is_empty() => Decides::Calls(Vec::new()),
            None => Decides::AnyCounted,
        };
        let quiet = match json.get("quiet") {
            Some(Value::Number(n)) => n.as_u64().map_or(QuietFor::Never, QuietFor::Seconds),
            Some(Value::String(_)) => QuietFor::Session,
            _ => QuietFor::Never,
        };
        Ok(Behaviour {
            kinds,
            total: number("total").and_then(|n| u32::try_from(n).ok()),
            reset: matchers("/behaviour/reset", json.get("reset"))?,
            gap: number("gap"),
            decides,
            reason: json
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned),
            quiet,
        })
    }

    /// What `call` is to the behaviour, before any state is read.
    pub(crate) fn classify(
        &self,
        call: &ToolCall<'_>,
        ctx: &Context<'_>,
        models: &CommandModels,
    ) -> Class {
        if self.reset.iter().any(|m| m.matches(call, ctx, models)) {
            return Class::Reset;
        }
        let decided = match &self.decides {
            Decides::AnyCounted => Decided::Yes,
            Decides::Calls(ms) if ms.iter().any(|m| m.matches(call, ctx, models)) => Decided::Yes,
            Decides::Calls(_) => Decided::No,
        };
        if self.kinds.is_empty() {
            return match decided {
                Decided::Yes => Class::Decided,
                Decided::No => Class::Untouched,
            };
        }
        match self
            .kinds
            .iter()
            .position(|k| k.calls.iter().any(|m| m.matches(call, ctx, models)))
        {
            Some(i) => Class::Counted(i, decided),
            None => Class::Untouched,
        }
    }

    /// The call of class `class` against `state` at `now`: whether it is decided, and the state after it.
    pub(crate) fn step(
        &self,
        class: Class,
        state: &BehaviourState,
        now: Moment,
    ) -> (Decided, BehaviourState) {
        let mut st = state.clone();
        let decided = match class {
            Class::Untouched => Decided::No,
            Class::Reset => {
                st.counts.clear();
                Decided::No
            }
            Class::Decided | Class::Counted(..) if st.is_quiet(now) => Decided::No,
            Class::Decided => Decided::Yes,
            Class::Counted(i, decides) => {
                if let (Some(gap), Some(last)) = (self.gap, st.last)
                    && now > last.after(gap)
                {
                    st.counts.clear();
                }
                st.last = Some(now);
                let Some(kind) = self.kinds.get(i) else {
                    return (Decided::No, st);
                };
                let n = st.counts.entry(kind.name.clone()).or_default();
                *n += 1;
                let n = *n;
                let total: u32 = st.counts.values().sum();
                if kind.limit.is_some_and(|l| n >= l) || self.total.is_some_and(|t| total >= t) {
                    st.counts.clear();
                    decides
                } else {
                    Decided::No
                }
            }
        };
        if decided == Decided::Yes {
            st.quiet = match self.quiet {
                QuietFor::Never => st.quiet,
                QuietFor::Seconds(s) => QuietUntil::Moment(now.after(s)),
                QuietFor::Session => QuietUntil::Session,
            };
        }
        (decided, st)
    }
}

/// What a call is to one behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// Not counted, reset or decided: no state is read (09.47).
    Untouched,
    /// Restarts the counts.
    Reset,
    /// Counted as the kind at this index; decided if it brings a count to its bound.
    Counted(usize, Decided),
    /// Decided outright (a behaviour without `count`).
    Decided,
}

/// Whether a behaviour decides a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decided {
    Yes,
    No,
}

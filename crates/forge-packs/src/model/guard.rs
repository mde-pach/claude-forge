//! What a policy judges calls by (spec 04 Formats): the cases of `deny` and `ask`, and the calls it counts, read once
//! with their patterns compiled. A call is told one way wherever a policy names one ([`Call`]).

pub(super) mod written;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::command_pattern::CommandMatcher;
use super::permission::{Decision, FileRule, PermissionRule};
use crate::ids::RoleName;
use written::JudgesFile;

/// A name or value with `*` wildcards, matched whole.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// What a call does to files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touches {
    /// It reads them, or may.
    Read,
    /// It changes them, or may.
    Edit,
    /// It writes them whole.
    Write,
}

/// Files a call reads, changes or writes.
#[derive(Debug, Clone)]
pub struct CallFiles {
    /// What the call does to them.
    pub touches: Touches,
    /// The files.
    pub files: Vec<FileRule>,
}

/// A call of the agent (04.123): all that is given holds.
#[derive(Debug, Clone, Default)]
pub struct Call {
    /// A command it runs, one of these; empty: whatever it is.
    pub commands: Vec<CommandMatcher>,
    /// The tool, one of these; empty: whatever tool.
    pub tools: Vec<PermissionRule>,
    /// The files it names, any of these; empty: whatever files.
    pub files: Vec<CallFiles>,
    /// The roles its files name, each with where it is written in the policy file.
    roles: Vec<(String, RoleName)>,
    /// The MCP servers its tools are of, where Forge's hook judges it, each with where it is written.
    servers: Vec<(String, String)>,
}

/// Calls Forge's own code judges (04.111).
#[derive(Debug, Clone)]
pub struct Run {
    /// The code's name, without `forge/`.
    pub decider: String,
    /// The commands it judges; empty: every one.
    pub of: Vec<Call>,
    /// Where it is written in the policy file.
    pub(crate) at: String,
}

/// Who holds a case's call.
#[derive(Debug, Clone)]
pub enum Holder {
    /// Forge's hook.
    Forge(Call),
    /// Claude Code, which is given these rules in its settings: any of them.
    ClaudeCode(Vec<PermissionRule>),
}

/// One case of `deny` or `ask`.
#[derive(Debug, Clone)]
pub enum Case {
    /// A call.
    Call {
        /// The call, by who holds it.
        holder: Box<Holder>,
        /// Its reason; `None`: the policy's description.
        says: Option<String>,
    },
    /// What Forge's own code finds.
    Run(Run),
}

impl Case {
    /// The calls Forge judges by it.
    fn calls(&self) -> &[Call] {
        match self {
            Case::Call { holder, .. } => match &**holder {
                Holder::Forge(call) => std::slice::from_ref(call),
                Holder::ClaudeCode(_) => &[],
            },
            Case::Run(run) => &run.of,
        }
    }
}

/// Calls counted together.
#[derive(Debug, Clone)]
pub struct Count {
    /// The count that decides.
    pub times: u32,
    /// The calls.
    pub of: Vec<Call>,
}

/// Calls that are decided once they are repeated (spec 04.118–04.124): counted per agent, a decision when a count is
/// reached, then a quiet time.
#[derive(Debug, Clone)]
pub struct Repeated {
    /// What it decides.
    pub decision: Decision,
    /// The counts; a call counts in the first it is of.
    pub counts: Vec<Count>,
    /// The sum of the counts that decides.
    pub total: Option<u32>,
    /// The calls that restart the counts.
    pub reset_by: Vec<Call>,
}

impl Repeated {
    fn calls(&self) -> impl Iterator<Item = &Call> {
        self.counts.iter().flat_map(|c| &c.of).chain(&self.reset_by)
    }

    /// Every role the files of its calls name.
    pub fn roles(&self) -> impl Iterator<Item = &RoleName> {
        self.calls().flat_map(|call| &call.roles).map(|(_, role)| role)
    }
}

/// What a policy judges calls by.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "JudgesFile")]
#[schemars(with = "JudgesFile")]
pub struct Judges {
    /// One line: what it guards, and the reason the agent reads.
    pub description: String,
    /// The question asked when nobody is there to answer (04.92).
    pub review: Option<String>,
    /// What it refuses.
    pub deny: Vec<Case>,
    /// What it asks about.
    pub ask: Vec<Case>,
    /// The calls it counts.
    pub repeated: Option<Repeated>,
}

impl Judges {
    /// What a policy's file, `written`, holds of it.
    pub(crate) fn of_file(written: Value) -> Value {
        const KEYS: [&str; 5] = ["description", "review", "let", "deny", "ask"];
        let Value::Object(mut fields) = written else { return written };
        fields.retain(|key, _| KEYS.contains(&key.as_str()));
        Value::Object(fields)
    }

    /// Its cases that decide `decision`, in order.
    pub fn cases(&self, decision: Decision) -> &[Case] {
        match decision {
            Decision::Deny => &self.deny,
            Decision::Ask => &self.ask,
        }
    }

    /// Every call it names.
    fn calls(&self) -> impl Iterator<Item = &Call> {
        let cases = self.deny.iter().chain(&self.ask).flat_map(Case::calls);
        cases.chain(self.repeated.iter().flat_map(Repeated::calls))
    }

    /// Every role the files of its calls name, with where it is written.
    pub(crate) fn roles(&self) -> impl Iterator<Item = &(String, RoleName)> {
        self.calls().flat_map(|call| &call.roles)
    }

    /// Every MCP server whose tools Forge's hook judges by its calls, with where it is written.
    pub(crate) fn servers(&self) -> impl Iterator<Item = &(String, String)> {
        self.calls().flat_map(|call| &call.servers)
    }

    /// Whether it judges no call (a policy made of sandbox settings).
    pub(crate) fn is_empty(&self) -> bool {
        self.deny.is_empty() && self.ask.is_empty() && self.repeated.is_none()
    }

    /// Whether it asks.
    pub(crate) fn asks(&self) -> bool {
        !self.ask.is_empty() || self.repeated.as_ref().is_some_and(|r| r.decision == Decision::Ask)
    }
}

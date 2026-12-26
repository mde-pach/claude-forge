//! What a policy judges calls by (spec 04 Formats): the entries of `deny` and `ask`, and the calls it counts, read once
//! with their patterns compiled.

use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_core::template::{Braces, Hole, Template};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::command_pattern::{CommandFields, CommandMatcher};
use super::permission::{Decision, FileTool, PermissionRule, RuleTool, Spec};
use super::values::FilePatterns;
use crate::fields::{OneOrMany, part, refused_at};
use crate::ids::{FactName, RoleName};
use crate::issues::ptr;
use forge_core::duration;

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

/// The texts a policy names once (`let`), put where `{name}` stands.
#[derive(Debug, Clone, Default)]
pub(crate) struct Named(BTreeMap<String, String>);

/// A `{name}` in a text of a policy.
struct LetHole(String);

impl Hole for LetHole {
    fn parse(name: &str) -> Result<LetHole, String> {
        Ok(LetHole(name.to_owned()))
    }

    // the shell's `${HOME}`
    fn is_text(before: &str, _name: &str) -> bool {
        before.ends_with('$')
    }
}

impl Named {
    /// `text` with each name replaced; braces that hold none stay (a regular expression's `{6}`).
    pub(crate) fn put<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let Ok(template) = Template::<LetHole>::read(text, Braces::Alternatives) else { return text.into() };
        let named = |LetHole(name): &LetHole| self.0.get(name).cloned().unwrap_or_else(|| format!("{{{name}}}"));
        template.fill(|hole| named(hole).into()).into()
    }
}

/// Calls an entry refuses by what they do to files, or by their tool.
#[derive(Debug, Clone)]
pub struct Calls {
    /// The rules, as Claude Code writes them (`Read(**/.env)`): any of them.
    pub rules: Vec<PermissionRule>,
    /// Whether Claude Code is given them in its settings, and decides them itself.
    pub settings: bool,
    /// The roles they name, each with where it is written in the policy file.
    pub(crate) roles: Vec<(String, RoleName)>,
}

/// Commands an engine decider judges (04.111).
#[derive(Debug, Clone)]
pub struct Run {
    /// The decider's name, without `forge/`.
    pub decider: String,
    /// The fact it reads.
    pub fact: Option<FactName>,
    /// The commands it judges; empty: every one.
    pub commands: Vec<CommandMatcher>,
    /// Where it is written in the policy file.
    pub(crate) at: String,
}

/// One entry of `deny` or `ask`.
#[derive(Debug, Clone)]
pub enum Entry {
    /// A command.
    Command(Box<CommandMatcher>),
    /// Calls by their files or their tool.
    Calls(Calls),
    /// What a decider finds.
    Run(Run),
}

/// What a counted call is.
#[derive(Debug, Clone)]
pub enum CallTarget {
    /// A tool, by name with `*` wildcards.
    Tool(Wild),
    /// A shell call running this command.
    Command(Box<CommandMatcher>),
}

/// What a call does to files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touches {
    /// It reads them, or may.
    Read,
    /// It changes them, or may.
    Edit,
}

/// Files a counted call reads or edits.
#[derive(Debug, Clone)]
pub struct CallFiles {
    /// What the call does to them.
    pub touches: Touches,
    /// The files.
    pub files: FilePatterns,
    /// Where they are written in the policy file.
    pub(crate) at: String,
}

/// A counted call (04.123).
#[derive(Debug, Clone)]
pub struct CallMatcher {
    /// The tool or the command.
    pub target: CallTarget,
    /// The files it names, any of these; empty: whatever files.
    pub files: Vec<CallFiles>,
}

/// Calls counted together.
#[derive(Debug, Clone)]
pub struct Count {
    /// The count that decides; `None`: they only count toward the total.
    pub times: Option<u32>,
    /// The calls.
    pub of: Vec<CallMatcher>,
}

/// How long a policy stays quiet after deciding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quiet {
    /// These many seconds.
    Seconds(u64),
    /// The rest of the session.
    Session,
}

/// Calls that are decided once they are repeated (spec 04.118–04.124): counted per agent, a decision when a count is
/// reached, then a quiet period.
#[derive(Debug, Clone)]
pub struct Repeated {
    /// What it decides.
    pub decision: Decision,
    /// The counts; a call counts in the first it is of.
    pub counts: Vec<Count>,
    /// The sum of the counts that decides.
    pub total: Option<u32>,
    /// The calls that restart the counts.
    pub reset_by: Vec<CallMatcher>,
    /// Seconds after the last counted call past which the counts restart.
    pub forget_after: Option<u64>,
    /// How long it stays quiet after deciding; `None`: not at all.
    pub quiet_for: Option<Quiet>,
}

impl Repeated {
    /// Every file list of its calls, with its place in the policy file.
    pub(crate) fn placed_files(&self) -> impl Iterator<Item = (&str, &FilePatterns)> {
        let calls = self.counts.iter().flat_map(|c| &c.of).chain(&self.reset_by);
        calls.flat_map(|call| &call.files).map(|f| (f.at.as_str(), &f.files))
    }

    /// Every file list of its calls.
    pub fn files(&self) -> impl Iterator<Item = &FilePatterns> {
        self.placed_files().map(|(_, files)| files)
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
    pub deny: Vec<Entry>,
    /// What it asks about.
    pub ask: Vec<Entry>,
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

    /// Its entries that decide `decision`, in order.
    pub fn entries(&self, decision: Decision) -> &[Entry] {
        match decision {
            Decision::Deny => &self.deny,
            Decision::Ask => &self.ask,
        }
    }

    /// Whether it judges no call (a policy made of sandbox entries).
    pub(crate) fn is_empty(&self) -> bool {
        self.deny.is_empty() && self.ask.is_empty() && self.repeated.is_none()
    }

    /// Whether it asks.
    pub(crate) fn asks(&self) -> bool {
        !self.ask.is_empty() || self.repeated.as_ref().is_some_and(|r| r.decision == Decision::Ask)
    }
}

/// The part of a policy file that judges calls.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct JudgesFile {
    /// One line: what the policy guards. The agent reads it as the reason.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    description: String,
    /// Beside `ask`: the question asked when nobody is there to answer.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    review: Option<String>,
    /// Texts named once, put where `{name}` stands in a command or a regular expression.
    #[serde(rename = "let")]
    named: Option<BTreeMap<String, String>>,
    /// What is refused.
    deny: Option<OneOrMany<Written<EntryFile>>>,
    /// What a person is asked about.
    ask: Option<OneOrMany<Written<EntryFile>>>,
}

/// A command alone, or with more keys.
#[derive(Debug, Clone, JsonSchema)]
#[serde(untagged)]
enum Written<T> {
    /// The command as it is typed.
    Command(String),
    /// The keys.
    Keys(T),
}

// a text is the command, anything else the keys, read with their own error (an untagged enum would lose it)
impl<'de, T: DeserializeOwned> Deserialize<'de> for Written<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Written<T>, D::Error> {
        match Value::deserialize(d)? {
            Value::String(command) => Ok(Written::Command(command)),
            keys => part(&keys, "").map(Written::Keys).map_err(serde::de::Error::custom),
        }
    }
}

/// One thing refused or asked about: `command`; `read`, `edit` or `write`; `tool`; `run`; or `repeated`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
struct EntryFile {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    command: CommandFields,
    /// Reading one of these files, with any tool or command: `**/.env`, `~/.netrc`, `@role`.
    read: Option<OneOrMany<String>>,
    /// Changing one of these files.
    edit: Option<OneOrMany<String>>,
    /// Writing one of these files whole.
    write: Option<OneOrMany<String>>,
    /// Calling a tool, as Claude Code's permission rules name it: `WebFetch(domain:example.com)`.
    tool: Option<OneOrMany<String>>,
    /// Beside `read`, `edit`, `write` or `tool`: Claude Code is given the rule in its settings and decides it itself,
    /// for its sandboxed commands too. Left out, Forge's hook decides, and says why.
    via: Option<Settings>,
    /// The engine's code that decides: `forge/package-add`.
    #[schemars(regex(pattern = r"^forge/[a-z][a-z0-9-]*$"))]
    run: Option<String>,
    /// Beside `run`: what the code is given.
    with: Option<RunWith>,
    /// Beside `run`: the commands it judges; left out, every command.
    commands: Option<OneOrMany<Written<CommandFields>>>,
    /// Calls decided once an agent made them this many times. A call counts in the first list that holds it. Once in a
    /// policy.
    repeated: Option<OneOrMany<CountFile>>,
    /// Beside `repeated`: the calls of every list together that decide.
    #[schemars(range(min = 1))]
    total: Option<u32>,
    /// Beside `repeated`: the calls after which the counts start again.
    reset_by: Option<OneOrMany<Written<CallFile>>>,
    /// Beside `repeated`: the time without a counted call after which the counts start again (`1000s`, `10m`).
    forget_after: Option<String>,
    /// Beside `repeated`: how long nothing is decided after a decision: a time (`120s`), or `session`.
    quiet_for: Option<String>,
}

/// Claude Code's settings.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Settings {
    Settings,
}

/// What a decider is given.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunWith {
    /// The fact it reads.
    #[schemars(with = "String")]
    fact: FactName,
}

/// Calls counted together.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CountFile {
    /// The count that decides; left out, the calls only count toward `total`.
    #[schemars(range(min = 1))]
    times: Option<u32>,
    /// The calls.
    of: OneOrMany<Written<CallFile>>,
}

/// A counted call: `command` or `tool`, narrowed to those that read or edit some files.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
struct CallFile {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    command: CommandFields,
    /// The tool's name: `Grep`, `mcp__serena__*`.
    tool: Option<String>,
    /// Only calls reading one of these files: globs and `@role`s.
    read: Option<OneOrMany<String>>,
    /// Only calls changing one of these files; beside `read`, either will do.
    edit: Option<OneOrMany<String>>,
}

/// Every element, with its pointer from `at`.
fn placed<'a, T>(list: &'a OneOrMany<T>, at: &str) -> Vec<(String, &'a T)> {
    match list {
        OneOrMany::One(one) => vec![(at.to_owned(), one)],
        OneOrMany::Many(many) => many.iter().enumerate().map(|(i, one)| (ptr(at, i), one)).collect(),
    }
}

/// The command at `at`, which must be one.
fn command(written: &Written<CommandFields>, at: &str, named: &Named) -> Result<CommandMatcher, String> {
    match written {
        Written::Command(text) => CommandMatcher::typed(text, at, named),
        Written::Keys(fields) => fields.read(at, named)?.ok_or_else(|| refused_at(at, "`command` is missing")),
    }
}

impl CallFile {
    fn read(&self, at: &str, named: &Named) -> Result<CallMatcher, String> {
        let target = match (self.command.read(at, named)?, &self.tool) {
            (Some(command), None) => CallTarget::Command(Box::new(command)),
            (None, Some(tool)) if tool.contains('(') => {
                let why = "a tool's name alone; its files are given by `read` and `edit`";
                return Err(refused_at(&ptr(at, "tool"), why));
            }
            (None, Some(tool)) => CallTarget::Tool(Wild::new(tool)),
            _ => return Err(refused_at(at, "a counted call is a `command` or a `tool`")),
        };
        let mut files = Vec::new();
        for (key, touches, written) in [("read", Touches::Read, &self.read), ("edit", Touches::Edit, &self.edit)] {
            let Some(written) = written else { continue };
            let at = ptr(at, key);
            let read = FilePatterns::parse(written.as_slice());
            files.push(CallFiles { touches, files: read.map_err(|e| refused_at(&ptr(&at, e.index), e.why))?, at });
        }
        Ok(CallMatcher { target, files })
    }
}

/// The calls at `at`.
fn calls(list: &OneOrMany<Written<CallFile>>, at: &str, named: &Named) -> Result<Vec<CallMatcher>, String> {
    let read = |(at, call): (String, &Written<CallFile>)| match call {
        Written::Command(text) => {
            let command = CommandMatcher::typed(text, &at, named)?;
            Ok(CallMatcher { target: CallTarget::Command(Box::new(command)), files: Vec::new() })
        }
        Written::Keys(call) => call.read(&at, named),
    };
    let calls: Vec<CallMatcher> = placed(list, at).into_iter().map(read).collect::<Result<_, _>>()?;
    if calls.is_empty() { Err(refused_at(at, "no call is given")) } else { Ok(calls) }
}

/// The seconds of `text`, the value of a time key at `at`.
fn seconds(text: &str, at: &str) -> Result<u64, String> {
    let whole = duration::parse(text).filter(|d| d.subsec_nanos() == 0).map(|d| d.as_secs()).filter(|s| *s > 0);
    whole.ok_or_else(|| refused_at(at, format!("{text} is no time in whole seconds: 90s, 10m, 2h")))
}

impl EntryFile {
    /// Refuses, at `at`, an entry about nothing or several things, and a key beside what it does not go with.
    fn check(&self, at: &str) -> Result<(), String> {
        let files = self.read.is_some() || self.edit.is_some() || self.write.is_some();
        let (tool, run, repeated) = (self.tool.is_some(), self.run.is_some(), self.repeated.is_some());
        let about = [self.command.command.is_some(), files, tool, run, repeated];
        if about.into_iter().filter(|given| *given).count() != 1 {
            return Err(refused_at(at, "an entry gives one of command; read, edit or write; tool; run; repeated"));
        }
        let beside = [
            ("via", self.via.is_some(), files || tool, "read`, `edit`, `write` or `tool"),
            ("with", self.with.is_some(), run, "run"),
            ("commands", self.commands.is_some(), run, "run"),
            ("total", self.total.is_some(), repeated, "repeated"),
            ("reset_by", self.reset_by.is_some(), repeated, "repeated"),
            ("forget_after", self.forget_after.is_some(), repeated, "repeated"),
            ("quiet_for", self.quiet_for.is_some(), repeated, "repeated"),
        ];
        match beside.into_iter().find(|(_, given, there, _)| *given && !there) {
            Some((key, _, _, of)) => Err(refused_at(&ptr(at, key), format!("`{key}` goes with `{of}`"))),
            None => Ok(()),
        }
    }

    /// The entry it is, when it tells no command and counts no calls.
    fn read(&self, at: &str, named: &Named) -> Result<Entry, String> {
        let Some(run) = &self.run else { return self.calls(at).map(Entry::Calls) };
        let commands_at = ptr(at, "commands");
        let commands = self.commands.as_ref().map(|list| {
            let read = placed(list, &commands_at).into_iter().map(|(at, c)| command(c, &at, named));
            read.collect::<Result<Vec<_>, _>>()
        });
        let commands = commands.transpose()?;
        if commands.as_ref().is_some_and(Vec::is_empty) {
            return Err(refused_at(&commands_at, "no command is given: none would be judged (04.110)"));
        }
        Ok(Entry::Run(Run {
            decider: run.strip_prefix("forge/").unwrap_or(run).to_owned(),
            fact: self.with.as_ref().map(|w| w.fact.clone()),
            commands: commands.unwrap_or_default(),
            at: at.to_owned(),
        }))
    }

    /// The calls it counts, `lists` being its `repeated`.
    fn counted(
        &self,
        lists: &OneOrMany<CountFile>,
        at: &str,
        decision: Decision,
        named: &Named,
    ) -> Result<Repeated, String> {
        let counts_at = ptr(at, "repeated");
        let read = |(at, count): (String, &CountFile)| {
            if count.times.is_none() && self.total.is_none() {
                return Err(refused_at(&at, "without `times` or `total`, no number of calls decides"));
            }
            Ok(Count { times: count.times, of: calls(&count.of, &ptr(&at, "of"), named)? })
        };
        let counts: Vec<Count> = placed(lists, &counts_at).into_iter().map(read).collect::<Result<_, _>>()?;
        if counts.is_empty() {
            return Err(refused_at(&counts_at, "no call is counted"));
        }
        let reset_by = self.reset_by.as_ref().map(|list| calls(list, &ptr(at, "reset_by"), named)).transpose()?;
        let forget_after = self.forget_after.as_ref().map(|t| seconds(t, &ptr(at, "forget_after"))).transpose()?;
        let quiet_for = match self.quiet_for.as_deref() {
            None => None,
            Some("session") => Some(Quiet::Session),
            Some(time) => Some(Quiet::Seconds(seconds(time, &ptr(at, "quiet_for"))?)),
        };
        let reset_by = reset_by.unwrap_or_default();
        Ok(Repeated { decision, counts, total: self.total, reset_by, forget_after, quiet_for })
    }

    /// The calls told by `read`, `edit`, `write` or `tool`.
    fn calls(&self, at: &str) -> Result<Calls, String> {
        let settings = self.via.is_some();
        let (mut rules, mut roles) = (Vec::new(), Vec::new());
        for (key, tool, paths) in [
            ("read", FileTool::Read, &self.read),
            ("edit", FileTool::Edit, &self.edit),
            ("write", FileTool::Write, &self.write),
        ] {
            for (at, path) in paths.iter().flat_map(|p| placed(p, &ptr(at, key))) {
                let rule = PermissionRule::parse(&format!("{tool}({path})")).map_err(|e| refused_at(&at, e))?;
                if let Spec::Role(role) = rule.spec() {
                    if settings {
                        return Err(refused_at(&at, "Claude Code knows no role: write its paths (04.96)"));
                    }
                    roles.push((at, role.clone()));
                }
                rules.push(rule);
            }
        }
        for (at, tool) in self.tool.iter().flat_map(|t| placed(t, &ptr(at, "tool"))) {
            let rule = PermissionRule::parse(tool).map_err(|e| refused_at(&at, e))?;
            match rule.tool() {
                RuleTool::Named(name) if !settings => {
                    let tools = <FileTool as strum::VariantNames>::VARIANTS.join(", ");
                    let why =
                        format!("Forge's hook decides the file tools ({tools}); {name} needs `via: settings` (04.95)");
                    return Err(refused_at(&at, why));
                }
                RuleTool::File(file @ (FileTool::Read | FileTool::Edit | FileTool::Write)) if tool.contains('(') => {
                    let key = file.to_string().to_lowercase();
                    return Err(refused_at(&at, format!("files are given by `{key}: <path>` (04.95)")));
                }
                _ => rules.push(rule),
            }
        }
        if rules.is_empty() {
            Err(refused_at(at, "no file and no tool is given"))
        } else {
            Ok(Calls { rules, settings, roles })
        }
    }
}

impl TryFrom<JudgesFile> for Judges {
    type Error = String;

    fn try_from(file: JudgesFile) -> Result<Judges, String> {
        let named = Named(file.named.unwrap_or_default());
        for name in named.0.keys() {
            let plain = name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !plain {
                return Err(refused_at(&ptr("/let", name), "a name is lowercase letters, digits and dashes"));
            }
        }
        let mut judges = Judges {
            description: file.description,
            review: file.review,
            deny: Vec::new(),
            ask: Vec::new(),
            repeated: None,
        };
        for (key, decision, list) in [("/deny", Decision::Deny, file.deny), ("/ask", Decision::Ask, file.ask)] {
            let Some(list) = list else { continue };
            let entries = placed(&list, key);
            if entries.is_empty() {
                return Err(refused_at(key, "no entry is given"));
            }
            for (at, entry) in entries {
                let read = match entry {
                    Written::Command(text) => Entry::Command(Box::new(CommandMatcher::typed(text, &at, &named)?)),
                    Written::Keys(entry) => {
                        entry.check(&at)?;
                        match (entry.command.read(&at, &named)?, &entry.repeated) {
                            (Some(command), _) => Entry::Command(Box::new(command)),
                            (None, None) => entry.read(&at, &named)?,
                            (None, Some(_)) if judges.repeated.is_some() => {
                                let why = "a policy has one `repeated`: its calls are counted per policy (04.118)";
                                return Err(refused_at(&at, why));
                            }
                            (None, Some(lists)) => {
                                judges.repeated = Some(entry.counted(lists, &at, decision, &named)?);
                                continue;
                            }
                        }
                    }
                };
                match decision {
                    Decision::Deny => judges.deny.push(read),
                    Decision::Ask => judges.ask.push(read),
                }
            }
        }
        Ok(judges)
    }
}

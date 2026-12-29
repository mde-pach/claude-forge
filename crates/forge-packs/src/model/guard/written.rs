//! How a policy's file writes what it judges calls by: its cases and its calls, each read into the one way a call is
//! told ([`Call`]).

use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_core::glob::Polarity;
use forge_core::template::{Braces, Hole, Template};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Deserialize;
use serde_json::Value;

use super::{Call, CallFiles, Case, Count, Holder, Judges, Repeated, Run, Touches};
use crate::fields::{OneOrMany, refused_at, told_apart};
use crate::issues::ptr;
use crate::model::command_pattern::{CommandFields, CommandMatcher};
use crate::model::permission::{Decision, FilePlace, FileRule, FileTool, PermissionRule, RuleTool};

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

/// The part of a policy file that judges calls.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct JudgesFile {
    /// One line: what the policy guards. The agent reads it as the reason.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    description: String,
    /// The question Forge's reviewer answers when nobody is there to ask. Beside `ask`.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    review: Option<String>,
    /// Texts named once: `{name}` stands for one in a command or a regular expression.
    #[serde(rename = "let")]
    named: Option<BTreeMap<String, String>>,
    /// What is refused: a case, or a list of them.
    deny: Option<OneOrMany<CaseFile>>,
    /// What a person is asked about.
    ask: Option<OneOrMany<CaseFile>>,
}

/// One case: a command as it is typed, a call, calls that Forge's own code decides, or calls made too many times.
#[derive(Debug, Clone)]
enum CaseFile {
    Command(String),
    Call(Box<CaseCall>),
    Run(RunFile),
    Repeated(RepeatedFile),
}

impl JsonSchema for CaseFile {
    fn schema_name() -> Cow<'static, str> {
        "Case".into()
    }

    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let (run, repeated) = (g.subschema_for::<RunFile>(), g.subschema_for::<RepeatedFile>());
        let call = g.subschema_for::<CaseCall>();
        json_schema!({
            "description": "A command as it is typed, a call, calls Forge's own code decides (`run`), or calls made too many times (`repeated`).",
            "if": {"type": "string"},
            "then": {"minLength": 1},
            "else": {"if": {"required": ["run"]}, "then": run,
                     "else": {"if": {"required": ["repeated"]}, "then": repeated, "else": call}},
        })
    }
}

told_apart!(CaseFile { Value::is_string => CaseFile::Command, |w| w.get("run").is_some() => CaseFile::Run, |w| w.get("repeated").is_some() => CaseFile::Repeated; CaseFile::Call });

/// A call that is refused or asked about.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
struct CaseCall {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<CallFields>")]
    call: CallFields,
    /// Claude Code's own settings hold it, and decide for its sandboxed commands too. Left out, Forge decides, and says
    /// why.
    via: Option<Settings>,
    /// The reason of this case; left out, the description.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    says: Option<String>,
}

/// Claude Code's settings.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Settings {
    Settings,
}

/// Calls that Forge's own code decides.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunFile {
    /// The code: `forge/package-add`.
    #[schemars(regex(pattern = r"^forge/[a-z][a-z0-9-]*$"))]
    run: String,
    /// The commands it judges; left out, every command.
    of: Option<OneOrMany<CallFile>>,
}

/// Calls that an agent makes too many times in a row: decided once, then left alone for a while.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RepeatedFile {
    /// The calls counted together. A call counts in the first list that holds it.
    repeated: OneOrMany<CountFile>,
    /// Or this many of all the lists together.
    #[schemars(range(min = 1))]
    total: Option<u32>,
    /// The calls after which the counts start again.
    reset_by: Option<OneOrMany<CallFile>>,
}

/// Calls counted together.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CountFile {
    /// How many times.
    #[schemars(range(min = 1))]
    times: u32,
    /// The calls.
    of: OneOrMany<CallFile>,
}

/// A call: a command as it is typed, or the keys that tell it.
#[derive(Debug, Clone, JsonSchema)]
#[serde(untagged)]
enum CallFile {
    /// The command as it is typed.
    Command(String),
    /// The keys.
    Keys(Box<CallFields>),
}

told_apart!(CallFile { Value::is_string => CallFile::Command; CallFile::Keys });

/// What tells a call: all that is given holds.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
struct CallFields {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<CommandFields>")]
    command: CommandFields,
    /// A tool, as Claude Code's permission rules name it: `WebFetch(domain:example.com)`, `mcp__serena__*`.
    tool: Option<OneOrMany<String>>,
    /// It reads one of these files (`**/.env`, `~/.netrc`, `@role`), with a tool or by a redirection; in `deny`, a change
    /// of one too. Beside `command`, both hold: that command, reading one of these; a word of it that names one counts.
    read: Option<OneOrMany<String>>,
    /// It changes one of these files. Beside `read`, either.
    edit: Option<OneOrMany<String>>,
    /// It writes one of these files whole.
    write: Option<OneOrMany<String>>,
}

/// Every element, with its pointer from `at`; refused when there is none.
pub(crate) fn placed<'a, T>(list: &'a OneOrMany<T>, at: &str) -> Result<Vec<(String, &'a T)>, String> {
    if list.as_slice().is_empty() {
        return Err(refused_at(at, "the list is empty"));
    }
    Ok(list.placed(at).collect())
}

impl CallFile {
    fn read(&self, at: &str, named: &Named) -> Result<Call, String> {
        match self {
            CallFile::Command(text) => {
                Ok(Call { commands: vec![CommandMatcher::typed(text, at, named)?], ..Call::default() })
            }
            CallFile::Keys(keys) => keys.read(at, named, None, not_counted),
        }
    }
}

/// The calls at `at`.
fn calls(list: &OneOrMany<CallFile>, at: &str, named: &Named) -> Result<Vec<Call>, String> {
    placed(list, at)?.into_iter().map(|(at, call)| call.read(&at, named)).collect()
}

impl CallFields {
    /// The call told at `at`; `via` the settings, of files Claude Code knows; `refused`, why a tool does not tell one there.
    fn read(
        &self,
        at: &str,
        named: &Named,
        via: Option<Settings>,
        refused: fn(&PermissionRule) -> Option<String>,
    ) -> Result<Call, String> {
        let mut call = Call { commands: self.command.read(at, named)?, ..Call::default() };
        for (at, tool) in self.tool.iter().map(|t| placed(t, &ptr(at, "tool"))).collect::<Result<Vec<_>, _>>()?.concat()
        {
            let tool = PermissionRule::parse(tool).map_err(|e| refused_at(&at, e))?;
            if let Some(why) = refused(&tool) {
                return Err(refused_at(&at, why));
            }
            // Claude Code knows its own servers
            call.servers.extend(server_of(&tool).filter(|_| via.is_none()).map(|server| (at, server)));
            call.tools.push(tool);
        }
        for (key, touches, written) in [
            ("read", Touches::Read, &self.read),
            ("edit", Touches::Edit, &self.edit),
            ("write", Touches::Write, &self.write),
        ] {
            let Some(written) = written else { continue };
            let mut files = Vec::new();
            for (at, path) in placed(written, &ptr(at, key))? {
                let file = FileRule::parse(path).map_err(|e| refused_at(&at, e))?;
                if via.is_some()
                    && (file.polarity() == Polarity::Exclude || matches!(file.place(), FilePlace::Role { .. }))
                {
                    let why = "Claude Code's settings know no role and no `!`: write the paths (04.96)";
                    return Err(refused_at(&at, why));
                }
                if let FilePlace::Role { role, .. } = file.place() {
                    call.roles.push((at, role.clone()));
                }
                files.push(file);
            }
            call.files.push(CallFiles { touches, files });
        }
        if call.commands.is_empty() && call.tools.is_empty() && call.files.is_empty() {
            return Err(refused_at(at, "a call is told by `command`, `tool`, `read`, `edit` or `write`"));
        }
        Ok(call)
    }
}

impl CaseCall {
    fn read(&self, at: &str, named: &Named) -> Result<Case, String> {
        let refused = if self.via.is_some() { path_of } else { not_hooked };
        let call = self.call.read(at, named, self.via, refused)?;
        let holder = if self.via.is_some() { settings_of(&call, at)? } else { Holder::Forge(call) };
        Ok(Case::Call { holder: Box::new(holder), says: self.says.clone() })
    }
}

/// Why Forge's hook does not decide `tool`: it is asked about those that read, edit or search files, and those of an MCP
/// server (04.95).
fn not_hooked(tool: &PermissionRule) -> Option<String> {
    if let RuleTool::File(_) = tool.tool() {
        return path_of(tool);
    }
    if server_of(tool).is_some() {
        return None;
    }
    let tools = <FileTool as strum::VariantNames>::VARIANTS.join(", ");
    Some(format!(
        "Forge's hook decides the file tools ({tools}) and the tools of an MCP server a tool file describes (`mcp`); \
         {tool} needs `via: settings` (04.95)"
    ))
}

/// The MCP server `tool` is of, named without its files or input.
fn server_of(tool: &PermissionRule) -> Option<String> {
    let name = tool.to_string();
    let of = name.strip_prefix("mcp__").filter(|of| !of.contains('('))?;
    Some(of.split_once("__").map_or(of, |(server, _)| server).to_owned())
}

/// Why `tool` does not tell a counted call.
fn not_counted(tool: &PermissionRule) -> Option<String> {
    let given = tool.to_string().contains('(');
    given.then(|| "a tool's name alone; its files are given by `read`, `edit` and `write`".to_owned())
}

/// Why `tool`, a rule on a file tool, is written another way: its files are.
fn path_of(tool: &PermissionRule) -> Option<String> {
    let RuleTool::File(file) = *tool.tool() else { return None };
    let given = matches!(file, FileTool::Read | FileTool::Edit | FileTool::Write) && tool.to_string().contains('(');
    given.then(|| format!("files are given by `{}: <path>` (04.95)", file.to_string().to_lowercase()))
}

/// The rules Claude Code is given for `call` in its settings.
fn settings_of(call: &Call, at: &str) -> Result<Holder, String> {
    if !call.commands.is_empty() {
        let why = "Claude Code's settings know no such command: write `tool: \"Bash(<first words>:*)\"` (04.94)";
        return Err(refused_at(&ptr(at, "command"), why));
    }
    if !call.tools.is_empty() && !call.files.is_empty() {
        return Err(refused_at(
            &ptr(at, "tool"),
            "Claude Code's settings hold a tool or files, not both at once (04.94)",
        ));
    }
    let mut rules = Vec::new();
    rules.extend(call.tools.iter().cloned());
    for of in &call.files {
        let tool = match of.touches {
            Touches::Read => FileTool::Read,
            Touches::Edit => FileTool::Edit,
            Touches::Write => FileTool::Write,
        };
        rules.extend(of.files.iter().filter_map(|file| file.rule_of(tool)));
    }
    Ok(Holder::ClaudeCode(rules))
}

impl RunFile {
    fn read(&self, at: &str, named: &Named) -> Result<Case, String> {
        let of_at = ptr(at, "of");
        let of = self.of.as_ref().map(|list| calls(list, &of_at, named)).transpose()?.unwrap_or_default();
        if of.iter().any(|call| call.commands.is_empty()) {
            return Err(refused_at(
                &of_at,
                "Forge's own code judges commands: each call here gives a `command` (04.109)",
            ));
        }
        let decider = self.run.strip_prefix("forge/").unwrap_or(&self.run).to_owned();
        Ok(Case::Run(Run { decider, of, at: at.to_owned() }))
    }
}

impl RepeatedFile {
    fn read(&self, at: &str, decision: Decision, named: &Named) -> Result<Repeated, String> {
        let read = |(at, count): (String, &CountFile)| {
            Ok(Count { times: count.times, of: calls(&count.of, &ptr(&at, "of"), named)? })
        };
        let counts =
            placed(&self.repeated, &ptr(at, "repeated"))?.into_iter().map(read).collect::<Result<_, String>>()?;
        let reset_by = self.reset_by.as_ref().map(|list| calls(list, &ptr(at, "reset_by"), named)).transpose()?;
        Ok(Repeated { decision, counts, total: self.total, reset_by: reset_by.unwrap_or_default() })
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
        let mut repeated = None;
        let mut read = |key: &str, decision: Decision, list: Option<OneOrMany<CaseFile>>| {
            let mut cases = Vec::new();
            let Some(list) = list else { return Ok(cases) };
            for (at, case) in placed(&list, key)? {
                cases.push(match case {
                    CaseFile::Command(text) => {
                        let commands = vec![CommandMatcher::typed(text, &at, &named)?];
                        let holder = Box::new(Holder::Forge(Call { commands, ..Call::default() }));
                        Case::Call { holder, says: None }
                    }
                    CaseFile::Call(call) => call.read(&at, &named)?,
                    CaseFile::Run(run) => run.read(&at, &named)?,
                    CaseFile::Repeated(_) if repeated.is_some() => {
                        let why = "a policy has one `repeated`: its calls are counted per policy (04.118)";
                        return Err(refused_at(&at, why));
                    }
                    CaseFile::Repeated(counted) => {
                        repeated = Some(counted.read(&at, decision, &named)?);
                        continue;
                    }
                });
            }
            Ok(cases)
        };
        let deny = read("/deny", Decision::Deny, file.deny)?;
        let ask = read("/ask", Decision::Ask, file.ask)?;
        Ok(Judges { description: file.description, review: file.review, deny, ask, repeated })
    }
}

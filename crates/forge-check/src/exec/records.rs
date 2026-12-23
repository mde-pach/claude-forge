//! `grep` over logical records (04.38–04.40): a file read with the record syntax a data file gives (continued lines,
//! comment lines, the head that starts a record and names its key, the key that starts a stage), records kept by
//! key and by what comes before them in their stage, their bodies read by the patterns, or their commands read as
//! the command guard parses them (`installs`).

use std::path::Path;

use forge_core::pattern::Captures;
use forge_guard::model::{Does, OptionClass};
use forge_guard::{CommandModels, Context, Install, Line, Surroundings};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::grep::{
    CommandHole, GrepPattern, Installs, InstallsWhich, InsteadHole, OptionHole, RecordSyntax, Records,
};

/// The file's records under a syntax: each logical line, its continued lines joined by a space, comment lines left
/// out.
fn records(syntax: &RecordSyntax, text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    let mut current: Option<Record> = None;
    for (i, line) in text.lines().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        if syntax.comment.as_ref().is_some_and(|c| c.is_match(line)) {
            continue;
        }
        let (part, goes_on) = match syntax.continued.as_ref().and_then(|c| c.find(line)) {
            Some(m) => (&line[..m.start()], true),
            None => (line, false),
        };
        let rec = current.get_or_insert_with(Record::default);
        if !rec.text.is_empty() {
            rec.text.push(' ');
        }
        rec.starts.push((rec.text.len(), number));
        rec.text.push_str(part);
        if !goes_on && let Some(r) = current.take().filter(|r| !r.text.trim().is_empty()) {
            out.push(r);
        }
    }
    if let Some(r) = current.filter(|r| !r.text.trim().is_empty()) {
        out.push(r);
    }
    out
}

/// One logical record: its text and where each of its lines starts in it.
#[derive(Debug, Default)]
struct Record {
    text: String,
    /// (offset in `text`, 1-based line).
    starts: Vec<(usize, u32)>,
}

impl Record {
    /// The line of the file holding the text at `offset`.
    fn line_at(&self, offset: usize) -> u32 {
        self.starts.iter().take_while(|(o, _)| *o <= offset).last().map_or(1, |(_, l)| *l)
    }
}

/// What a records grep asks: its records, its patterns, how its commands are read.
pub(crate) struct Asks<'a> {
    pub(crate) records: &'a Records,
    pub(crate) patterns: &'a [GrepPattern],
    /// The rule's description, the message of a pattern that says nothing.
    pub(crate) description: &'a str,
    pub(crate) models: &'a CommandModels,
    /// The directory the file's commands are taken to run in (absolute).
    pub(crate) cwd: &'a Path,
}

/// The findings of a records grep in `text`: (1-based line, message), each once.
pub(crate) fn scan(asks: &Asks<'_>, text: &str) -> Vec<(u32, String)> {
    let r = asks.records;
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut seen = false;
    for rec in records(&r.syntax, text) {
        let Some(head) = r.syntax.head.captures(&rec.text) else {
            continue;
        };
        let key = head.get(1).map_or("", |m| m.as_str()).to_owned();
        let at = head.get(0).map_or(0, |m| m.end());
        let body = &rec.text[at..];
        if r.syntax.stage.as_deref().is_some_and(|s| same(s, &key)) {
            seen = false;
        }
        let keyed = r.key.is_empty() || r.key.iter().any(|k| same(k, &key));
        if keyed && (r.after.is_none() || seen) {
            for f in hits(asks, &rec, at, &key) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        seen |= r.after.as_ref().is_some_and(|a| a.key.iter().any(|k| same(k, &key)) && a.pattern.is_match(body));
    }
    out
}

/// What the patterns match in a record's body (after its head, at `at`), and its installs.
fn hits(asks: &Asks<'_>, rec: &Record, at: usize, key: &str) -> Vec<(u32, String)> {
    let body = &rec.text[at..];
    let matched = |p: &GrepPattern| -> Vec<(u32, String)> {
        let kept = p.pattern.captures_iter(body).filter(|caps| !p.leaves_out(caps));
        let hit = |caps: Captures<'_>| {
            let start = caps.get(0).map_or(0, |m| m.start());
            let message = p.message(&caps, Some(key)).unwrap_or_else(|| asks.description.to_owned());
            (rec.line_at(at + start), message)
        };
        kept.map(hit).collect()
    };
    let mut found: Vec<(u32, String)> = asks.patterns.iter().flat_map(matched).collect();
    if let Some(i) = &asks.records.installs {
        found.extend(installs(asks, rec, at, i));
    }
    found
}

/// The surroundings of a file's commands: no repository, no fact, nothing on disk (a record is read as written).
struct Detached;

impl Surroundings for Detached {
    fn fact(&self, _: &FactName) -> Option<String> {
        None
    }
    fn exists(&self, _: &Path) -> bool {
        false
    }
    fn is_executable(&self, _: &Path) -> bool {
        false
    }
    fn turn_changes(&self) -> forge_guard::TurnChanges {
        forge_guard::TurnChanges::Unknown
    }
    fn has_role(&self, _: &str, _: &RoleName) -> bool {
        false
    }
    fn role_is_empty(&self, _: &RoleName) -> bool {
        true
    }
}

/// The installs of a record's commands (04.40): those of the project's dependencies (`any`: the record's first), or
/// those that do not take the lock as it is (`unlocked`: each).
fn installs(asks: &Asks<'_>, rec: &Record, at: usize, i: &Installs) -> Vec<(u32, String)> {
    let body = &rec.text[at..];
    let start = forge_guard::line::Start { cwd: asks.cwd.to_path_buf(), home: None };
    let line = Line::parse(body, asks.models, &start);
    let ctx = Context { root: asks.cwd, cwd: asks.cwd, home: None, world: &Detached };
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for c in &line.commands {
        let one = Line { commands: vec![c.clone()], ..line.clone() };
        for inst in forge_guard::installs(&one, asks.models, &ctx) {
            if !inst.changes_project() {
                continue;
            }
            let Some(text) = reported(i, &inst, &c.text_from(inst.call.at)) else { continue };
            let word = c.words.get(inst.call.at).map_or("", |w| w.text.as_str());
            cursor = body.get(cursor..).and_then(|b| b.find(word)).map_or(cursor, |o| cursor + o);
            out.push((rec.line_at(at + cursor), text));
            if i.which == InstallsWhich::Any {
                return out;
            }
        }
    }
    out
}

/// What the rule says of an install of `command` it reports, if it reports it.
fn reported(i: &Installs, inst: &Install<'_>, command: &str) -> Option<String> {
    let says = match (i.which, inst.does) {
        (InstallsWhich::Any, Does::Sync | Does::Add | Does::Install) if !inst.requirements.is_empty() => {
            &i.says.requirements
        }
        (InstallsWhich::Any, Does::Sync | Does::Add) => &i.says.sync,
        (InstallsWhich::Unlocked, Does::Add) if !inst.packages.is_empty() => &i.says.packages,
        (InstallsWhich::Unlocked, Does::Sync | Does::Add) => return unlocked(i, inst, command),
        _ => return None,
    };
    Some(says.as_ref()?.fill(|CommandHole::Command| command.into()))
}

/// An install that may not take the lock as it is: the option that makes it take it, or a subcommand that does.
fn unlocked(i: &Installs, inst: &Install<'_>, command: &str) -> Option<String> {
    let locked = inst.call.options().of(OptionClass::Locked);
    match (locked.is_empty(), inst.does) {
        (true, Does::Sync) => None,
        // A subcommand that takes the lock by itself.
        (true, _) => {
            let subcommands = &inst.call.model.subcommands;
            let s = subcommands
                .iter()
                .find(|s| s.does == Some(Does::Sync) && s.options.of(OptionClass::Locked).is_empty())?;
            Some(i.says.instead.as_ref()?.fill(|hole| match hole {
                InsteadHole::Command => command.into(),
                InsteadHole::Instead => format!("{} {}", inst.call.name, s.first_name()).into(),
            }))
        }
        (false, _) if inst.has(OptionClass::Locked) => None,
        (false, _) => Some(i.says.option.as_ref()?.fill(|hole| match hole {
            OptionHole::Command => command.into(),
            OptionHole::Options => locked.join(" or ").into(),
        })),
    }
}

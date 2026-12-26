//! `grep` over logical records (04.38–04.40): a file read with the record syntax a data file gives (continued lines,
//! comment lines, the head that starts a record and names its key, the key that starts a stage), records kept by
//! key and by what comes before them in their stage, their bodies read by the patterns, or their commands read as
//! the guard parses them (`installs`).

use std::path::Path;

use forge_core::lines::{Logical, logical};
use forge_core::pattern::Captures;
use forge_guard::model::{Does, OptionKind};
use forge_guard::{CommandModels, Context, Install, Line, Surroundings};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::command::Subcommand;
use forge_packs::model::grep::{CommandHole, GrepPattern, Installs, RecordSyntax, Records, UnlockedHole};

/// The file's records under a syntax.
fn records(syntax: &RecordSyntax, text: &str) -> Vec<Logical> {
    let comment = |l: &str| syntax.comment.as_ref().is_some_and(|c| c.is_match(l));
    logical(text, comment, |l| Some(syntax.continued.as_ref()?.find(l)?.start()))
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
fn hits(asks: &Asks<'_>, rec: &Logical, at: usize, key: &str) -> Vec<(u32, String)> {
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

/// What the installs of a record's commands are told (04.40).
fn installs(asks: &Asks<'_>, rec: &Logical, at: usize, i: &Installs) -> Vec<(u32, String)> {
    let body = &rec.text[at..];
    let start = forge_guard::line::Start::at(asks.cwd);
    let line = Line::parse(body, asks.models, &start);
    let ctx = Context { root: asks.cwd, home: None, world: &Detached };
    let mut out = Vec::new();
    let mut cursor = 0usize;
    let mut first = true;
    for c in &line.commands {
        let one = Line { commands: vec![c.clone()], ..line.clone() };
        for inst in forge_guard::installs(&one, asks.models, &ctx) {
            if !inst.changes_project() {
                continue;
            }
            let command = c.text_from(inst.call.at);
            let listed = inst.does == Does::Install && !inst.requirements.is_empty();
            let of_project = listed || matches!(inst.does, Does::Sync | Does::Add);
            let any = i.any.as_ref().filter(|_| of_project && std::mem::take(&mut first));
            let any = any.map(|says| says.fill(|CommandHole::Command| command.as_str().into()));
            let said: Vec<String> = any.into_iter().chain(reported(i, &inst, &command)).collect();
            if said.is_empty() {
                continue;
            }
            let word = c.words.get(inst.call.at).map_or("", |w| w.text.as_str());
            cursor = body.get(cursor..).and_then(|b| b.find(word)).map_or(cursor, |o| cursor + o);
            out.extend(said.into_iter().map(|text| (rec.line_at(at + cursor), text)));
        }
    }
    out
}

/// What the rule says of an install of `command` that names packages, or may not take the lock as it is.
fn reported(i: &Installs, inst: &Install<'_>, command: &str) -> Option<String> {
    if inst.does == Does::Add && !inst.packages.is_empty() {
        return Some(i.packages.as_ref()?.fill(|CommandHole::Command| command.into()));
    }
    let locked = if matches!(inst.does, Does::Sync | Does::Add) { locked_form(inst)? } else { return None };
    Some(i.unlocked.as_ref()?.fill(|hole| match hole {
        UnlockedHole::Command => command.into(),
        UnlockedHole::Locked => locked.as_str().into(),
    }))
}

/// The form of an install that takes the lock as it is: with one of its options, or a subcommand that does by itself;
/// `None`: it already takes it, or its command has none.
fn locked_form(inst: &Install<'_>) -> Option<String> {
    let options = inst.call.options().of(OptionKind::Locked);
    if !options.is_empty() {
        let form = || format!("{} {}", inst.call.typed, options.join(" or "));
        return (!inst.has(OptionKind::Locked)).then(form);
    }
    let takes_it = |s: &&Subcommand| s.does == Some(Does::Sync) && s.options.of(OptionKind::Locked).is_empty();
    let by_itself = inst.call.model.subcommands.iter().find(takes_it).filter(|_| inst.does != Does::Sync)?;
    Some(format!("{} {}", inst.call.name, by_itself.first_name()))
}

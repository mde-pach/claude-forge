//! `grep` over logical records (04.38–04.40): a file read with the record syntax a data file gives (continued lines,
//! comment lines, the head that starts a record and names its key, the key that starts a stage), records kept by what
//! comes before them in their stage, read by the patterns, or their commands read as the guard parses them
//! (`installs`).

use std::path::Path;

use forge_core::lines::Traced;
use forge_guard::model::{Does, OptionKind};
use forge_guard::{CommandModels, Context, Install, Line, Surroundings};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::command::Subcommand;
use forge_packs::model::grep::{GrepPattern, InstallHole, InstallKind, LooksFor, Record, Records};

/// What a grep asks of records: which, what it looks for, how their commands are read.
pub(crate) struct Asks<'a> {
    pub(crate) records: &'a Records,
    pub(crate) looks_for: &'a LooksFor,
    /// The rule's description, the message of a pattern that says nothing.
    pub(crate) description: &'a str,
    pub(crate) models: &'a CommandModels,
    /// The directory the file's commands are taken to run in (absolute).
    pub(crate) cwd: &'a Path,
}

/// The findings of a grep of records in `text`: (1-based line, message), each once.
pub(crate) fn scan(asks: &Asks<'_>, text: &str) -> Vec<(u32, String)> {
    let Records { syntax, after } = asks.records;
    let mut out: Vec<(u32, String)> = Vec::new();
    // whether what the records must come after came before, in the stage
    let mut seen = false;
    for rec in syntax.records(text) {
        seen &= !rec.is(syntax.stage.as_deref());
        let read = after.is_none() || seen;
        for found in read.then(|| found(asks, &rec)).into_iter().flatten() {
            if !out.contains(&found) {
                out.push(found);
            }
        }
        seen |= after.as_ref().is_some_and(|after| after.is_match(&rec.text.text));
    }
    out
}

/// What the grep looks for that one record holds.
fn found(asks: &Asks<'_>, rec: &Record) -> Vec<(u32, String)> {
    let (kind, says) = match asks.looks_for {
        LooksFor::Patterns(patterns) => {
            return patterns.iter().flat_map(|p| matched(p, &rec.text, asks.description)).collect();
        }
        LooksFor::Installs(kind, says) => (*kind, says),
    };
    if !rec.is(asks.records.syntax.commands.as_deref()) {
        return Vec::new();
    }
    let says = |command: &str, locked: &str| match says {
        None => asks.description.to_owned(),
        Some(says) => says.fill(|hole| match hole {
            InstallHole::Command => command.into(),
            InstallHole::Locked => locked.into(),
        }),
    };
    installs(asks, &rec.text, rec.body, kind, &says)
}

/// What `pattern` matches in a record.
fn matched(pattern: &GrepPattern, rec: &Traced, description: &str) -> Vec<(u32, String)> {
    let kept = pattern.pattern.captures_iter(&rec.text).filter(|caps| !pattern.leaves_out(caps));
    kept.map(|caps| {
        let message = pattern.message(&caps).unwrap_or_else(|| description.to_owned());
        (rec.line_at(pattern.place(&caps)), message)
    })
    .collect()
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

/// The installs of `kind` of a record's commands, which start at `at`, each as `says` tells it: its command, and the
/// form that takes the lock (04.40).
fn installs(
    asks: &Asks<'_>,
    rec: &Traced,
    at: usize,
    kind: InstallKind,
    says: &dyn Fn(&str, &str) -> String,
) -> Vec<(u32, String)> {
    let body = &rec.text[at..];
    let start = forge_guard::line::Start::at(asks.cwd);
    let line = Line::parse(body, asks.models, &start);
    let ctx = Context { root: asks.cwd, home: None, world: &Detached };
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for c in &line.commands {
        let one = Line { commands: vec![c.clone()], ..line.clone() };
        for inst in forge_guard::installs(&one, asks.models, &ctx) {
            if !inst.changes_project() {
                continue;
            }
            let Some(locked) = reported(kind, &inst) else { continue };
            let word = c.words.get(inst.call.at).map_or("", |w| w.text.as_str());
            cursor = body.get(cursor..).and_then(|b| b.find(word)).map_or(cursor, |o| cursor + o);
            out.push((rec.line_at(at + cursor), says(&c.text_from(inst.call.at), &locked)));
            if kind == InstallKind::Any {
                return out;
            }
        }
    }
    out
}

/// Whether an install is one of `kind`: the form of it that takes the lock, empty where that says nothing of it.
fn reported(kind: InstallKind, inst: &Install<'_>) -> Option<String> {
    let of_project = matches!(inst.does, Does::Sync | Does::Add);
    let names_packages = inst.does == Does::Add && !inst.packages.is_empty();
    match kind {
        InstallKind::Any => {
            let listed = inst.does == Does::Install && !inst.requirements.is_empty();
            (listed || of_project).then(String::new)
        }
        InstallKind::Packages => names_packages.then(String::new),
        InstallKind::Unlocked => (of_project && !names_packages).then(|| locked_form(inst))?,
    }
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

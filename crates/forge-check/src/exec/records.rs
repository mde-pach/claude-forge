//! `grep` over logical records (04.38–04.40): a file read with the record syntax a data file gives (continued lines,
//! comment lines, the head that starts a record and names its key, the key that starts a stage), records kept by
//! key and by what comes before them in their stage, their bodies read by the patterns, or their commands read as
//! the command guard parses them (`installs`).

use std::path::Path;

use forge_guard::model::{Does, OptionClass};
use forge_guard::{CommandModels, Context, Line, Surroundings};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::grep::{Installs, InstallsWhich, RecordSyntax, Records};

use super::pattern::{Compiled, message};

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
        let (part, goes_on) = match syntax.continued.as_ref().and_then(|c| c.regex().find(line).ok().flatten()) {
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

/// What a records grep asks besides its patterns.
pub(crate) struct Asks<'a> {
    pub(crate) records: &'a Records,
    pub(crate) models: &'a CommandModels,
    /// The directory the file's commands are taken to run in (absolute).
    pub(crate) cwd: &'a Path,
}

/// The findings of a records grep in `text`: (1-based line, message), each once.
pub(crate) fn scan(
    asks: &Asks<'_>,
    text: &str,
    compiled: &[Compiled],
    description: &str,
) -> Result<Vec<(u32, String)>, String> {
    let r = asks.records;
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut seen = false;
    for rec in records(&r.syntax, text) {
        let Ok(Some(head)) = r.syntax.head.regex().captures(&rec.text) else {
            continue;
        };
        let key = head.get(1).map_or("", |m| m.as_str()).to_owned();
        let at = head.get(0).map_or(0, |m| m.end());
        let body = &rec.text[at..];
        if r.syntax.stage.as_deref().is_some_and(|s| same(s, &key)) {
            seen = false;
        }
        let wanted = (r.key.is_empty() || r.key.iter().any(|k| same(k, &key))) && (r.after.is_none() || seen);
        if wanted {
            let mut found: Vec<(u32, String)> = Vec::new();
            for c in compiled {
                for caps in c.regex.captures_iter(body).flatten() {
                    if super::pattern::dropped(c, &caps) {
                        continue;
                    }
                    let start = c.at.and_then(|g| caps.get(g)).or_else(|| caps.get(0)).map_or(0, |m| m.start());
                    found.push((
                        rec.line_at(at + start),
                        forge_core::template::fill(&message(c, &caps, description), &[("key", &key)]),
                    ));
                }
            }
            if let Some(i) = &r.installs {
                found.extend(installs(asks, &rec, at, i));
            }
            for f in found {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        if let Some(a) = &r.after
            && a.key.iter().any(|k| same(k, &key))
            && a.pattern.is_match(body)
        {
            seen = true;
        }
    }
    Ok(out)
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
    let says = |kind: &str, command: &str, vars: &[(&str, String)]| {
        i.says.get(kind).map(|t| {
            forge_core::template::render(t, |n| match n {
                "command" => Some(command.to_owned()),
                n => vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone()),
            })
        })
    };
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for c in &line.commands {
        let one = Line { commands: vec![c.clone()], ..line.clone() };
        for inst in forge_guard::installs(&one, asks.models, &ctx) {
            if inst.elsewhere || inst.has(OptionClass::DryRun) {
                continue;
            }
            let command = c.text_from(inst.call.at);
            let found = match (i.which, inst.does) {
                (InstallsWhich::Any, Does::Sync | Does::Add | Does::Install) => {
                    if !inst.requirements.is_empty() {
                        says("requirements", &command, &[])
                    } else if inst.does == Does::Install {
                        None
                    } else {
                        says("sync", &command, &[])
                    }
                }
                (InstallsWhich::Unlocked, Does::Add) if !inst.packages.is_empty() => says("packages", &command, &[]),
                (InstallsWhich::Unlocked, Does::Sync | Does::Add) => {
                    let locked = inst.call.options().of(OptionClass::Locked);
                    if locked.is_empty() && inst.does == Does::Sync {
                        None
                    } else if locked.is_empty() {
                        // A subcommand that takes the lock by itself.
                        inst.call
                            .model
                            .subcommands
                            .iter()
                            .find(|s| s.does == Some(Does::Sync) && s.options.of(OptionClass::Locked).is_empty())
                            .and_then(|s| {
                                says(
                                    "instead",
                                    &command,
                                    &[("instead", format!("{} {}", inst.call.name, s.first_name()))],
                                )
                            })
                    } else if inst.has(OptionClass::Locked) {
                        None
                    } else {
                        says("option", &command, &[("options", locked.join(" or "))])
                    }
                }
                _ => None,
            };
            let Some(text) = found else { continue };
            let word = c.words.get(inst.call.at).map_or("", |w| w.text.as_str());
            let offset = body.get(cursor..).and_then(|b| b.find(word)).map_or(cursor, |o| cursor + o);
            cursor = offset;
            out.push((rec.line_at(at + offset), text));
            if i.which == InstallsWhich::Any {
                return out;
            }
        }
    }
    out
}

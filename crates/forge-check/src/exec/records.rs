//! `grep` over logical records (04.38–04.40): a file read with the record syntax a data file gives (continued lines,
//! comment lines, the head that starts a record and names its key, the key that starts a stage), records kept by
//! key and by what comes before them in their stage, their bodies read by the patterns, or their commands read as
//! the command guard parses them (`installs`).

use std::collections::BTreeMap;
use std::path::Path;

use fancy_regex::Regex;
use forge_guard::model::{Does, OptionClass, Target};
use forge_guard::{CommandModels, Context, Line, Surroundings};
use forge_packs::ids::{FactName, RoleName};
use serde::Deserialize;
use serde_json::Value;

use super::pattern::{Compiled, message};

/// The record syntax (`data/<name>.yaml`, 04.38).
pub(crate) struct Syntax {
    continued: Option<Regex>,
    comment: Option<Regex>,
    head: Regex,
    stage: Option<String>,
}

#[derive(Deserialize)]
struct SyntaxWire {
    continued: Option<String>,
    comment: Option<String>,
    head: String,
    stage: Option<String>,
}

impl Syntax {
    /// The syntax a data's entries give.
    pub(crate) fn of(entries: &BTreeMap<String, Value>) -> Result<Syntax, String> {
        let map: serde_json::Map<String, Value> = entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let w: SyntaxWire =
            serde_json::from_value(Value::Object(map)).map_err(|e| format!("its record syntax: {e}"))?;
        let re = |p: &str| Regex::new(p).map_err(|e| format!("its record syntax: {e}"));
        Ok(Syntax {
            continued: w.continued.as_deref().map(re).transpose()?,
            comment: w.comment.as_deref().map(re).transpose()?,
            head: re(&w.head)?,
            stage: w.stage,
        })
    }

    /// The file's records: each logical line, its continued lines joined by a space, comment lines left out.
    fn records(&self, text: &str) -> Vec<Record> {
        let mut out = Vec::new();
        let mut current: Option<Record> = None;
        for (i, line) in text.lines().enumerate() {
            let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if self.comment.as_ref().is_some_and(|c| c.is_match(line).unwrap_or(false)) {
                continue;
            }
            let (part, goes_on) = match self.continued.as_ref().and_then(|c| c.find(line).ok().flatten()) {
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

/// `after: {key, pattern}` (04.39).
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct After {
    key: Vec<String>,
    pattern: String,
}

/// Which installs `installs` reports (04.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Which {
    /// The record's first install of the project's dependencies.
    Any,
    /// Each install that does not take the lock as it is.
    Unlocked,
}

/// `installs: {which, says}` (04.40).
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Installs {
    which: Which,
    says: BTreeMap<String, String>,
}

/// What a records grep asks besides its patterns.
pub(crate) struct Asks<'a> {
    pub(crate) syntax: &'a Syntax,
    pub(crate) keys: &'a [String],
    pub(crate) after: Option<&'a After>,
    pub(crate) installs: Option<&'a Installs>,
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
    let after = asks.after.map(|a| Regex::new(&a.pattern).map(|re| (a, re))).transpose().map_err(|e| e.to_string())?;
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut seen = false;
    for rec in asks.syntax.records(text) {
        let Ok(Some(head)) = asks.syntax.head.captures(&rec.text) else {
            continue;
        };
        let key = head.get(1).map_or("", |m| m.as_str()).to_owned();
        let at = head.get(0).map_or(0, |m| m.end());
        let body = &rec.text[at..];
        if asks.syntax.stage.as_deref().is_some_and(|s| same(s, &key)) {
            seen = false;
        }
        let wanted = (asks.keys.is_empty() || asks.keys.iter().any(|k| same(k, &key))) && (after.is_none() || seen);
        if wanted {
            let mut found: Vec<(u32, String)> = Vec::new();
            for c in compiled {
                for caps in c.regex.captures_iter(body).flatten() {
                    if super::pattern::dropped(c, &caps) {
                        continue;
                    }
                    let start = c.at.and_then(|g| caps.get(g)).or_else(|| caps.get(0)).map_or(0, |m| m.start());
                    found.push((rec.line_at(at + start), message(c, &caps, description).replace("{key}", &key)));
                }
            }
            if let Some(i) = asks.installs {
                found.extend(installs(asks, &rec, at, i));
            }
            for f in found {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        if let Some((a, re)) = &after
            && a.key.iter().any(|k| same(k, &key))
            && re.is_match(body).unwrap_or(false)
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
            let mut s = t.replace("{command}", command);
            for (k, v) in vars {
                s = s.replace(&format!("{{{k}}}"), v);
            }
            s
        })
    };
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for c in &line.commands {
        let one = Line { commands: vec![c.clone()], ..line.clone() };
        for inst in forge_guard::installs(&one, asks.models, &ctx) {
            if inst.target == Target::Elsewhere || inst.has(OptionClass::DryRun) {
                continue;
            }
            let command = c.text_from(inst.call.at);
            let found = match (i.which, inst.does) {
                (Which::Any, Does::Sync | Does::Add | Does::Install) => {
                    if !inst.requirements.is_empty() {
                        says("requirements", &command, &[])
                    } else if inst.does == Does::Install {
                        None
                    } else {
                        says("sync", &command, &[])
                    }
                }
                (Which::Unlocked, Does::Add) if !inst.packages.is_empty() => says("packages", &command, &[]),
                (Which::Unlocked, Does::Sync | Does::Add) => {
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
            if i.which == Which::Any {
                return out;
            }
        }
    }
    out
}

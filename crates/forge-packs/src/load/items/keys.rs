//! A rule's `keys` enforcement (spec 04.49–04.55, 04.128): its files with their formats, and its assertions, each
//! operation given only the parameters it takes, its message only what the operation says.

use forge_core::glob::{Dialect, Glob};
use forge_core::template::Template;
use forge_core::version::Version;

use super::SetupRef;
use super::compile::Compile;
use crate::ids::{ActionId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::keys::{
    AtLeast, By, Comparison, EntryRead, KeyAssert, KeyCheck, KeyHole, KeyPlaces, KeySet, KeySetKey, KeyWord, Keys,
    KeysFile, Loosen, NewEntries, Order, OtherFile, Pick, Requirement, Split, Switch, VersionAtLeast, duration,
};
use crate::model::values::{DataFormat, LiteralPath};
use crate::wire::keys as wk;

/// A `keys` enforcement written at `p`; `None` when its places are refused, and without the assertions that are; its
/// setup reference is checked once setups are compiled.
pub(super) fn keys(
    w: &wk::Keys,
    p: &str,
    file: &FileRef,
    setups: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Keys> {
    let mut c = Compile { file, ctx };
    let setup = w.setup.as_ref().and_then(|s| c.setup(s, ptr(p, "setup"), setups));
    let pick = w.pick.unwrap_or_default();
    let places = c.places(w, pick, p);
    let at = ptr(p, "assert");
    let assert = |(i, a)| c.assertion(a, w.setup.is_some(), &ptr(&at, i));
    let asserts = w.assert.iter().enumerate().filter_map(assert).collect();
    Some(Keys { places: places?, pick, absent: w.absent, setup, asserts })
}

impl Compile<'_, '_> {
    fn setup(&mut self, s: &wk::KeysSetup, p: String, refs: &mut Vec<SetupRef>) -> Option<(SetupId, ActionId)> {
        let (Ok(setup), Ok(action)) = (SetupId::parse(&s.setup), ActionId::parse(&s.action)) else {
            return self.refused(p, "setup names a setup id and an action id");
        };
        let file = self.file.clone();
        refs.push(SetupRef { file, pointer: p, setup: setup.clone(), action: action.clone() });
        Some((setup, action))
    }

    /// The format of the file `path` (a glob: of its name), which the `config-formats` data gives (03.59).
    fn format(&mut self, path: &str, pointer: impl Into<String>) -> Option<DataFormat> {
        let format = self.ctx.names.engine.format_of(path);
        format.or_else(|| {
            let why = "has no format: a config-formats entry gives it by its name or extension (03.59)";
            self.refused(pointer, format!("{path} {why}"))
        })
    }

    /// The places it reads (04.50): its files, or a tool's configuration locations.
    fn places(&mut self, w: &wk::Keys, pick: Pick, p: &str) -> Option<KeyPlaces> {
        let files = match (&w.files, &w.config) {
            (Some(files), None) => files,
            (None, Some(tool)) => {
                return self.ctx.resolve::<ToolId>(tool, self.file, ptr(p, "config")).map(KeyPlaces::Config);
            }
            _ => return self.refused(p, "keys reads files or a tool's config, one of them (04.50)"),
        };
        let at = ptr(p, "files");
        if files.is_empty() {
            return self.refused(at, "no file is given, so nothing is read (04.50)");
        }
        let places: Vec<_> = files.iter().enumerate().map(|(i, f)| self.place(f, pick, &ptr(&at, i))).collect();
        places.into_iter().collect::<Option<_>>().map(KeyPlaces::Files)
    }

    fn place(&mut self, f: &wk::KeysFile, pick: Pick, p: &str) -> Option<KeysFile> {
        let at = ptr(p, "file");
        if pick == Pick::First && !f.file.is_literal() {
            let why = format!("{} is a pattern: pick: first reads each file by its path (04.50)", f.file);
            return self.refused(at, why);
        }
        let format = f.format.or_else(|| self.format(f.file.as_str(), at))?;
        // an INI file's section is one name
        if let Some(table) = f.table.as_ref().filter(|t| format == DataFormat::Ini && t.segments().len() > 1) {
            let why = format!("{} is an INI file: its table is one section's name, not {table} (04.50)", f.file);
            return self.refused(ptr(p, "table"), why);
        }
        Some(KeysFile { file: f.file.clone(), format, table: f.table.clone(), always: f.always.is_some() })
    }

    /// The other file a requirement reads.
    fn other(&mut self, path: &LiteralPath, pointer: String) -> Option<OtherFile> {
        Some(OtherFile { path: path.clone(), format: self.format(path.as_str(), pointer)? })
    }

    fn assertion(&mut self, a: &wk::Assert, setup: bool, p: &str) -> Option<KeyAssert> {
        let check = match (a.op, a.present) {
            (None, Some(presence)) => Some(KeyCheck::Require(Requirement::Present(presence))),
            (Some(op), None) => self.check(op, (a, setup), p),
            _ => self.refused(p, "an assertion gives op or present, one of them (04.128)"),
        };
        let known = self.parameters(a, p);
        let file = match &a.file {
            Some(path) => {
                let pointer = ptr(p, "file");
                let glob = Glob::new(path.as_str(), Dialect::FILES)
                    .map_err(|e| self.refused::<()>(pointer.clone(), e))
                    .ok()?;
                let format = self.format(path.as_str(), pointer)?;
                Some(KeysFile { file: glob, format, table: None, always: true })
            }
            None => None,
        };
        let says = self.template::<KeyHole>(&a.says, ptr(p, "says"))?;
        let check = check?;
        self.said(&says, &check, (a, setup), ptr(p, "says"))?;
        known.then(|| KeyAssert {
            keys: a.key.as_slice().to_vec(),
            check,
            says,
            file,
            if_: a.if_.clone(),
            entries: entry_read(a),
        })
    }

    /// Whether every parameter given is one its operation takes.
    fn parameters(&mut self, a: &wk::Assert, p: &str) -> bool {
        let takes = a.op.map_or(&[][..], takes);
        let other: Vec<&str> = given(a).filter(|name| !takes.contains(name)).collect();
        for name in &other {
            self.refused::<()>(ptr(p, name), format!("{name} is not a parameter of its operation"));
        }
        other.is_empty()
    }

    /// The message holds only what the operation says, and the wildcards its keys have.
    fn said(
        &mut self,
        says: &Template<KeyHole>,
        check: &KeyCheck,
        (a, setup): (&wk::Assert, bool),
        pointer: String,
    ) -> Option<()> {
        let words = check.words();
        let captures = a.key.as_slice().iter().map(|k| k.captures()).max().unwrap_or(0);
        for hole in says.holes() {
            let why = match hole {
                KeyHole::Word(KeyWord::File | KeyWord::Table | KeyWord::Key) => continue,
                KeyHole::Word(KeyWord::Setup) if setup => continue,
                KeyHole::Word(KeyWord::Setup) => "the enforcement names no setup (04.54)",
                KeyHole::Word(word) if words.contains(word) => continue,
                KeyHole::EntryAt(_) if words.contains(&KeyWord::Entry) => continue,
                KeyHole::Captured(c) if c.number() <= captures => continue,
                KeyHole::Captured(_) => "the assertion's key has fewer wildcards",
                KeyHole::Word(_) | KeyHole::EntryAt(_) => "the assertion's operation does not say it",
            };
            return self.refused(pointer, format!("{says} names a placeholder nothing fills: {why} (04.49)"));
        }
        Some(())
    }

    /// What the operation `op` asserts, with its parameters.
    fn check(&mut self, op: wk::KeyOp, (a, setup): (&wk::Assert, bool), p: &str) -> Option<KeyCheck> {
        let by = || By { by: a.by.as_ref().map(|b| b.as_slice().to_vec()), all: a.all.clone() };
        let switch = || Switch { value: a.value.clone(), unless: a.unless.clone() };
        let compare = |c| Some(KeyCheck::Compare(c));
        let require = |r| Some(KeyCheck::Require(r));
        match op {
            wk::KeyOp::NoNewEntries => compare(Comparison::NoNewEntries(NewEntries {
                by: by(),
                by_default: a.by_default.clone().unwrap_or_default(),
                values_matching: a.values_matching.clone(),
            })),
            wk::KeyOp::NoRemovedEntries => compare(Comparison::NoRemovedEntries),
            wk::KeyOp::CoverageByPrefix => compare(Comparison::CoverageByPrefix(by())),
            wk::KeyOp::StaysOn => compare(Comparison::StaysOn(switch())),
            wk::KeyOp::StaysOff => compare(Comparison::StaysOff(switch())),
            wk::KeyOp::Unchanged => compare(Comparison::Unchanged),
            wk::KeyOp::NoLoosen => {
                compare(Comparison::NoLoosen(Loosen { order: self.order(a, p)?, inherit: a.inherit.is_some() }))
            }
            wk::KeyOp::AtLeast => {
                let seconds = self.seconds(a.at_least.as_deref(), p)?;
                require(Requirement::AtLeast(AtLeast { seconds, unit: a.unit, durations: a.durations.is_some() }))
            }
            wk::KeyOp::VersionAtLeast => {
                let version = match a.version.as_deref().map(|v| (v, Version::parse(v))) {
                    Some((v, Err(e))) => return self.refused(ptr(p, "version"), format!("the version {v:?}: {e}")),
                    Some((_, Ok(version))) => Some(version),
                    None if setup => None,
                    None => {
                        return self
                            .refused(p, "version-at-least needs version, or a setup that writes the key (04.54)");
                    }
                };
                let (pattern, required) = (a.pattern.clone(), a.required.is_some());
                require(Requirement::VersionAtLeast(VersionAtLeast { version, pattern, required }))
            }
            wk::KeyOp::ContainsAny => match a.values.as_deref().unwrap_or_default() {
                [] => self.refused(p, "contains-any needs values"),
                values => require(Requirement::ContainsAny(values.to_vec())),
            },
            wk::KeyOp::Satisfies => {
                let Some(of) = &a.of else { return self.refused(p, "satisfies needs of") };
                let file = self.other(&of.file, ptr(&ptr(p, "of"), "file"))?;
                require(Requirement::Satisfies { file, key: of.key.as_slice().to_vec() })
            }
            wk::KeyOp::SameMajor => {
                require(Requirement::SameMajor { with: a.with.as_ref().map(|w| w.as_slice().to_vec()) })
            }
            wk::KeyOp::InSet => {
                let Some(set) = &a.set else { return self.refused(p, "in-set needs set") };
                self.set(set, &ptr(p, "set")).map(|s| KeyCheck::Require(Requirement::InSet(s)))
            }
        }
    }

    /// The order a `no-loosen` compares by: its `levels`, an unset value on its `unset` level (the lowest without
    /// one), or its numbers.
    fn order(&mut self, a: &wk::Assert, p: &str) -> Option<Order> {
        let levels: Vec<Vec<String>> = match (&a.levels, a.stricter) {
            (Some(levels), None) => levels.iter().map(|l| l.as_slice().to_vec()).collect(),
            (None, Some(stricter)) if a.unset.is_none() => return Some(Order::Number(stricter)),
            (None, Some(_)) => {
                return self.refused(ptr(p, "unset"), "unset names one of levels, which numbers have not");
            }
            _ => return self.refused(p, "no-loosen compares by levels or by stricter, one of them"),
        };
        let unset = match a.unset.as_deref() {
            None => Some(0),
            Some("ignore") => None,
            Some(name) => {
                let level = levels.iter().position(|l| l.iter().any(|n| n == name));
                if level.is_none() {
                    return self.refused(ptr(p, "unset"), format!("{name} is neither ignore nor one of levels"));
                }
                level
            }
        };
        Some(Order::Levels { levels, unset })
    }

    /// The seconds of `at_least`: a duration, or the entry of a data that holds one (`<data>.<key>`).
    fn seconds(&mut self, at_least: Option<&str>, p: &str) -> Option<u64> {
        let Some(text) = at_least else { return self.refused(p, "at-least needs at_least") };
        let pointer = ptr(p, "at_least");
        let seconds = match duration(text) {
            Some(seconds) => Some(seconds),
            None if text.contains('.') => {
                let entry = self.ctx.data_entry(text, self.file, pointer.clone())?;
                self.ctx.names.data[entry.data()][entry.key()].as_str().and_then(duration)
            }
            None => None,
        };
        let Some(seconds) = seconds else {
            return self.refused(
                pointer,
                format!("{text} is no duration (3d, 72h, 7 days, P1W) nor a data entry holding one"),
            );
        };
        if seconds < 1.0 {
            return self.refused(pointer, format!("{text} is under a second, the least a duration asks for"));
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number of seconds")]
        Some(seconds as u64)
    }

    fn set(&mut self, w: &wk::KeySet, p: &str) -> Option<KeySet> {
        let file = self.other(&w.file, ptr(p, "file"));
        let mut keys = Vec::new();
        for (i, k) in w.keys.iter().enumerate() {
            let pointer = ptr(&ptr(&ptr(p, "keys"), i), "as");
            let says: Template<crate::model::keys::Captured> = self.template(&k.as_, pointer.clone())?;
            if says.holes().any(|c| c.number() > k.key.captures()) {
                return self.refused(pointer, format!("{} names a wildcard {} has not", k.as_, k.key));
            }
            keys.push(KeySetKey { key: k.key.clone(), says });
        }
        Some(KeySet { file: file?, workspaces: w.workspaces.is_some(), unless: w.unless.clone(), keys })
    }
}

/// The parameters an operation takes (04 Formats `keys`).
fn takes(op: wk::KeyOp) -> &'static [&'static str] {
    match op {
        wk::KeyOp::NoNewEntries => &["by", "all", "by_default", "values_matching"],
        wk::KeyOp::CoverageByPrefix => &["by", "all"],
        wk::KeyOp::StaysOn | wk::KeyOp::StaysOff => &["value", "unless"],
        wk::KeyOp::NoLoosen => &["levels", "stricter", "unset", "inherit"],
        wk::KeyOp::AtLeast => &["at_least", "unit", "durations"],
        wk::KeyOp::VersionAtLeast => &["version", "pattern", "required"],
        wk::KeyOp::ContainsAny => &["values"],
        wk::KeyOp::Satisfies => &["of"],
        wk::KeyOp::SameMajor => &["with"],
        wk::KeyOp::InSet => &["set"],
        wk::KeyOp::NoRemovedEntries | wk::KeyOp::Unchanged => &[],
    }
}

/// The operation parameters an assertion gives.
fn given(a: &wk::Assert) -> impl Iterator<Item = &'static str> {
    let given = [
        ("by", a.by.is_some()),
        ("all", a.all.is_some()),
        ("by_default", a.by_default.is_some()),
        ("values_matching", a.values_matching.is_some()),
        ("value", a.value.is_some()),
        ("unless", a.unless.is_some()),
        ("levels", a.levels.is_some()),
        ("stricter", a.stricter.is_some()),
        ("unset", a.unset.is_some()),
        ("inherit", a.inherit.is_some()),
        ("at_least", a.at_least.is_some()),
        ("unit", a.unit.is_some()),
        ("durations", a.durations.is_some()),
        ("version", a.version.is_some()),
        ("pattern", a.pattern.is_some()),
        ("required", a.required.is_some()),
        ("values", a.values.is_some()),
        ("of", a.of.is_some()),
        ("with", a.with.is_some()),
        ("set", a.set.is_some()),
    ];
    given.into_iter().filter(|(_, is)| *is).map(|(name, _)| name)
}

fn entry_read(a: &wk::Assert) -> EntryRead {
    EntryRead {
        split: a.split.as_deref().map(|s| match s {
            "words" => Split::Words,
            "lines" => Split::Lines,
            separator => Split::On(separator.to_owned()),
        }),
        value_flags: a.value_flags.clone().unwrap_or_default(),
        each: a.each.clone(),
        allowed: a.allowed.clone(),
        patterns: a.patterns.clone().unwrap_or_default(),
        matching: a.matching.clone(),
        ignore_space: a.ignore_space.is_some(),
        object_key: a.object_key.clone(),
    }
}

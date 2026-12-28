//! A rule's `check` of settings (spec 04.49–04.55, 04.128): its files with their formats, and its checks, each
//! given only the parameters its test takes, its message only what the test says.

use std::collections::BTreeMap;

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments};
use forge_core::template::Template;
use forge_core::version::Version;

use super::SetupRef;
use super::compile::Compile;
use crate::ids::{ActionId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::cond::At;
use crate::load::{Ctx, file_test};
use crate::model::settings::{
    Check, Cut, Entries, Levels, Must, Never, Place, Places, SettingHole, SettingWord, Settings, Test,
};
use crate::model::support::Tool;
use crate::model::value_at::ValueAt;
use crate::model::values::{self, DataFormat};
use crate::wire::rule as wr;
use crate::wire::settings as ws;
use forge_core::duration;

/// The checks of settings written at `p`, in the files the rule's `scope` names where nothing nearer does; `None` when
/// a part of them is refused. Its setup reference is checked once setups are compiled.
pub(super) fn settings(
    w: &ws::Settings,
    p: &str,
    (file, tools, scope): (&FileRef, &BTreeMap<ToolId, Tool>, Option<&wr::Scope>),
    setups: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Settings> {
    let mut c = Compile { file, ctx };
    let new_file = w.new_file.as_ref().and_then(|new| c.setup(&new.setup, ptr(&ptr(p, "new_file"), "setup"), setups));
    let of = c.entry_files(&w.entry, &[], p);
    let places = match &w.settings {
        Some(places) => {
            if of.as_ref().is_some_and(|of| !of.is_every_file()) {
                let why = "settings says where they are: write it, or which files, not both (04.50)";
                c.refused::<()>(ptr(p, "settings"), why);
            }
            c.places(places, &ptr(p, "settings")).map(Some)
        }
        None => c.whole_files(w, scope, p).map(|()| None),
    };
    if w.missing_file.is_some() && w.check.iter().all(|c| c.never.is_none()) {
        c.refused::<()>(ptr(p, "missing_file"), "missing_file goes with never, and no check has it (04.51)");
    }
    // a tool whose own file has issues is reported there
    let selects = match &places {
        None => true,
        Some(Some(Places::Tool(tool))) => tools.get(tool).is_none_or(|t| t.selects_codes().is_some()),
        Some(_) => false,
    };
    let says = w.entry.says.as_deref();
    if says.is_some() && w.check.iter().all(|c| c.says.is_some()) {
        c.refused::<()>(ptr(p, "says"), "each check says its own message, so nothing says this one (04.55)");
    }
    let at = ptr(p, "check");
    let checks: Vec<_> = (w.check.iter().enumerate())
        .map(|(i, w)| {
            let own = ptr(&at, i);
            let says =
                w.says.as_deref().map(|text| (text, ptr(&own, "says"))).or(says.map(|text| (text, ptr(p, "says"))));
            c.check(w, says, selects, &own)
        })
        .collect();
    let checks = checks.into_iter().collect::<Option<_>>()?;
    Some(Settings { of: of?, places: places?, missing_is_empty: w.missing_file.is_some(), new_file, checks })
}

impl Compile<'_, '_> {
    fn setup(&mut self, written: &str, p: String, refs: &mut Vec<SetupRef>) -> Option<(SetupId, ActionId)> {
        let ids = written.split_once('#').map(|(setup, action)| (SetupId::parse(setup), ActionId::parse(action)));
        let Some((Ok(setup), Ok(action))) = ids else {
            return self.refused(p, format!("{written} is not <setup id>#<action id> (04.54)"));
        };
        let file = self.file.clone();
        refs.push(SetupRef { file, pointer: p, setup: setup.clone(), action: action.clone() });
        Some((setup, action))
    }

    /// The format of the file `path` (a glob: of its name), which the `config-formats` data gives (03.59).
    fn format(&mut self, path: &str, pointer: impl Into<String>) -> Option<DataFormat> {
        self.ctx.format(path, self.file, pointer.into())
    }

    /// The files checked whole, the entry's or else the rule's, are named, and each has a format.
    fn whole_files(&mut self, w: &ws::Settings, scope: Option<&wr::Scope>, p: &str) -> Option<()> {
        let (list, pointer) = match (&w.entry.set.files, scope.and_then(|s| s.reads.files.as_ref())) {
            (Some(own), _) => (own.as_slice(), ptr(p, "files")),
            (None, Some(scope)) => (scope.as_slice(), "/scope/files".to_owned()),
            (None, None) => {
                return self.refused(p, "nothing says which files are checked: write files, or settings (04.50)");
            }
        };
        let at = At { file: self.file, pointer, site: () };
        file_test::with_format(list, &at, &self.ctx.names, &mut self.ctx.issues)
    }

    /// Where the settings are (04.50): files, the first there is of them, or a tool's configuration files.
    fn places(&mut self, w: &ws::Places, p: &str) -> Option<Places> {
        match w {
            ws::Places::Tool(tool) => self.ctx.resolve::<ToolId>(tool, self.file, p.to_owned()).map(Places::Tool),
            ws::Places::Files(files) => {
                if !files.iter().any(|f| matches!(f, ws::File::Table(_))) {
                    return self
                        .refused(p, "these files are checked whole: name them in files, without settings (04.50)");
                }
                self.files(files, p).map(Places::Files)
            }
            ws::Places::First(ws::First { first }) => {
                let p = ptr(p, "first");
                let places = self.files(first, &p)?;
                if let Some(i) = places.iter().position(|place| !place.file.is_literal()) {
                    let why = format!("{} is a pattern: first takes paths (04.50)", places[i].file);
                    return self.refused(p, why);
                }
                Some(Places::First(places))
            }
        }
    }

    fn files(&mut self, files: &[ws::File], p: &str) -> Option<Vec<Place>> {
        let mut places = Vec::new();
        for (i, file) in files.iter().enumerate() {
            let p = ptr(p, i);
            match file {
                ws::File::Whole(file) => places.push(self.place(file, None, &p)),
                ws::File::Table(ws::Table { files, key }) => {
                    places.extend(files.as_slice().iter().map(|file| self.place(file, Some(key), &p)));
                }
            }
        }
        places.into_iter().collect()
    }

    fn place(&mut self, file: &Glob, key: Option<&Segments>, p: &str) -> Option<Place> {
        let format = self.format(file.as_str(), p)?;
        // an INI file's section is one name
        if let Some(key) = key.filter(|k| format == DataFormat::Ini && k.segments().len() > 1) {
            let why = format!("{file} is an INI file: its key is one section's name, not {key} (04.50)");
            return self.refused(ptr(p, "key"), why);
        }
        Some(Place { file: file.clone(), format, key: key.map(KeyPath::from) })
    }

    /// A value a check reads in another file.
    fn value_at(&mut self, w: &ws::ValueAt, p: &str) -> Option<ValueAt> {
        let format = self.format(w.files.as_str(), ptr(p, "files"))?;
        let places = w.places.as_ref().map(|places| values::Places::new(Some(places)));
        Some(ValueAt { file: w.files.clone(), format, keys: w.key.clone(), places })
    }

    /// The check `w`, with its message or the entry's, and where that is written.
    fn check(&mut self, w: &ws::Check, says: Option<(&str, String)>, selects: bool, p: &str) -> Option<Check> {
        let test = match (&w.never, &w.must) {
            (Some(never), None) => self.never(never, w, p).map(Test::Never),
            (None, Some(must)) => self.must(must, w, p),
            _ => self.refused(p, "a check says never or must, one of them (04.49)"),
        };
        let mut fits = self.parameters(w, p) & self.cuts(w, p);
        if matches!(w.only, Some(ws::Only::Selected)) && !selects {
            let why = "selected asks which codes a tool's config selects: `settings` names no tool whose `config.codes` says `selected_by` (04.52)";
            self.refused::<()>(ptr(p, "only"), why);
            fits = false;
        }
        let says = match says {
            Some((text, pointer)) => match (self.template::<SettingHole>(text, pointer.clone()), &test) {
                (Some(says), Some(test)) => self.said(&says, test, w, pointer).map(|()| Some(says)),
                _ => None,
            },
            None => Some(None),
        };
        let only = match &w.only {
            Some(ws::Only::Matching(patterns)) => patterns.clone(),
            Some(ws::Only::Selected) | None => Vec::new(),
        };
        let entries = Entries { cuts: w.entries.clone(), only };
        let (test, says) = (test?, says?);
        fits.then(|| Check {
            keys: w.key.clone(),
            when: w.when.clone(),
            test,
            says,
            entries,
            value_at: w.value_at.clone(),
        })
    }

    /// Whether every parameter given is one its test takes (04 Formats `check`).
    fn parameters(&mut self, w: &ws::Check, p: &str) -> bool {
        let never = w.never.as_ref();
        let counts = matches!(never, Some(ws::Never::Add | ws::Never::Remove));
        let must = w.must.as_ref();
        let given = [
            ("entries", !w.entries.is_empty(), counts || matches!(must, Some(ws::Must::HaveOneOf(_)))),
            ("only", w.only.is_some(), counts),
            ("value_at", w.value_at.is_some(), never.is_some()),
            ("levels", w.levels.is_some(), matches!(never, Some(ws::Never::Lower))),
            ("missing", w.missing.is_some(), must.is_some_and(|m| !matches!(m, ws::Must::BeSet))),
            (
                "numbers_are",
                w.numbers_are.is_some(),
                matches!(must, Some(ws::Must::AtLeast(least)) if duration::parse(least).is_some()),
            ),
            ("listed_in", w.listed_in.is_some(), matches!(must, Some(ws::Must::Matches(_)))),
        ];
        let mut fits = true;
        for (name, _, _) in given.into_iter().filter(|(_, given, taken)| *given && !taken) {
            self.refused::<()>(ptr(p, name), format!("{name} says nothing of what this check tests (04.49)"));
            fits = false;
        }
        fits
    }

    /// Whether its cuts say where a text is cut: `matches` alone, with the `only` that finds the pieces.
    fn cuts(&mut self, w: &ws::Check, p: &str) -> bool {
        let refused = w.entries.contains(&Cut::Matches)
            && (w.entries.len() > 1 || !matches!(w.only, Some(ws::Only::Matching(_))));
        if refused {
            self.refused::<()>(ptr(p, "entries"), "matches stands alone, and only says what it finds (04.51)");
        }
        !refused
    }

    /// The message holds only what the test says, and the wildcards its keys have.
    fn said(&mut self, says: &Template<SettingHole>, test: &Test, w: &ws::Check, pointer: String) -> Option<()> {
        let words = test.words();
        let captures = w.key.iter().map(|k| k.captures()).max().unwrap_or(0);
        for hole in says.holes() {
            let why = match hole {
                SettingHole::Word(SettingWord::File | SettingWord::Table | SettingWord::Key) => continue,
                SettingHole::Word(word) if words.contains(word) => continue,
                SettingHole::EntryAt(_) if words.contains(&SettingWord::Entry) => continue,
                SettingHole::Captured(n) if *n <= captures => continue,
                SettingHole::Captured(_) => "the check's key has fewer wildcards",
                SettingHole::Word(_) | SettingHole::EntryAt(_) => "what the check tests does not give it",
            };
            return self.refused(pointer, format!("{says} names a placeholder nothing fills: {why} (04.49)"));
        }
        Some(())
    }

    /// The change a check refuses.
    fn never(&mut self, never: &ws::Never, w: &ws::Check, p: &str) -> Option<Never> {
        let selected = matches!(w.only, Some(ws::Only::Selected));
        Some(match never {
            ws::Never::Add => Never::Add { selected },
            ws::Never::Remove => Never::Remove { selected },
            ws::Never::Change => Never::Change,
            ws::Never::AddOrChange => Never::AddOrChange,
            ws::Never::Lower => Never::Lower(self.levels(w, p)?),
            ws::Never::LowerOrRemove => Never::LowerOrRemove,
            ws::Never::RaiseOrRemoveLimit => Never::RaiseOrRemoveLimit,
            ws::Never::TurnOffOrRemove => Never::TurnOffOrRemove,
            ws::Never::Become(values) => Never::Become(values.as_slice().to_vec()),
        })
    }

    /// The levels of a `never: lower`, and the one named `unset`.
    fn levels(&mut self, w: &ws::Check, p: &str) -> Option<Levels> {
        const UNSET: &str = "unset";
        let Some(written) = &w.levels else {
            return self.refused(p, "never: lower needs levels, from the lowest to the highest (04.52)");
        };
        let levels: Vec<&[String]> = written.iter().map(|l| l.as_slice()).collect();
        let mut names: Vec<&String> = levels.iter().flat_map(|l| l.iter()).collect();
        names.sort_unstable();
        if let Some(twice) = names.windows(2).find(|w| w[0] == w[1]) {
            return self.refused(ptr(p, "levels"), format!("levels names {} twice (04.52)", twice[0]));
        }
        Some(Levels {
            unset: levels.iter().position(|l| l.iter().any(|n| n == UNSET)),
            levels: levels.iter().map(|l| l.iter().filter(|n| *n != UNSET).cloned().collect()).collect(),
        })
    }

    /// What a check asks of the value.
    fn must(&mut self, must: &ws::Must, w: &ws::Check, p: &str) -> Option<Test> {
        let always_there = matches!(must, ws::Must::BeSet);
        if w.missing.is_none() && !always_there {
            return self.refused(p, "missing says whether a setting that is not there is reported or allowed (04.53)");
        }
        let missing_fails = always_there || w.missing == Some(ws::Missing::Reported);
        if missing_fails
            && (w.listed_in.is_some() || matches!(must, ws::Must::BeInRangeOf(_) | ws::Must::SameMajorAs(_)))
        {
            let why = "this check compares settings that are there: missing: allowed (04.53)";
            return self.refused(ptr(p, "missing"), why);
        }
        let must = match must {
            ws::Must::BeSet => Must::BeSet,
            ws::Must::AtLeast(least) => self.at_least(least, w, p)?,
            ws::Must::HaveOneOf(entries) => Must::HaveOneOf(entries.as_slice().to_vec()),
            ws::Must::Matches(pattern) => {
                let listed_in = match &w.listed_in {
                    Some(listed) => Some(self.listed_in(listed, w, &ptr(p, "listed_in"))?),
                    None => None,
                };
                Must::Match { pattern: pattern.clone(), listed_in }
            }
            ws::Must::BeInRangeOf(range) => {
                Must::BeInRangeOf(self.value_at(range, &ptr(&ptr(p, "must"), "be_in_range_of"))?)
            }
            ws::Must::SameMajorAs(ws::SameMajor::EachOther) => Must::SameMajorAs(None),
            ws::Must::SameMajorAs(ws::SameMajor::Keys(keys)) => Must::SameMajorAs(Some(keys.clone())),
        };
        Some(Test::Must { must, missing_fails })
    }

    /// `at_least`: a duration, `numbers_are` saying what a number alone counts, or a version, which may name its program.
    fn at_least(&mut self, least: &str, w: &ws::Check, p: &str) -> Option<Must> {
        let pointer = ptr(&ptr(p, "must"), "at_least");
        let Some(lasts) = duration::parse(least) else {
            let (program, version) = match least.rsplit_once('@') {
                Some((program, version)) if !program.is_empty() => (Some(program.to_owned()), version),
                _ => (None, least),
            };
            return match Version::parse(version) {
                Ok(version) => Some(Must::AllowNothingBelow { program, version }),
                Err(_) => self.refused(
                    pointer,
                    format!("{least} is no duration (3d, 72h, 7 days, P1W) nor a version (0.9.17, npm@11.10.0)"),
                ),
            };
        };
        let seconds = lasts.as_secs();
        if seconds == 0 {
            return self.refused(pointer, format!("{least} is under a second, the least a duration asks for"));
        }
        let number = w.numbers_are.map(|unit| match unit {
            ws::Unit::Days => duration::DAY,
            ws::Unit::Minutes => 60,
            ws::Unit::Seconds => 1,
        });
        Some(Must::LastAtLeast { seconds, number })
    }

    /// The names a check is about, which a wildcard of its key matches.
    fn listed_in(&mut self, l: &ws::ValueAt, w: &ws::Check, p: &str) -> Option<ValueAt> {
        if !w.key.iter().all(|k| k.is_wild()) {
            return self.refused(p, "listed_in is about the names a wildcard of key matches, and it has none (04.128)");
        }
        self.value_at(l, p)
    }
}

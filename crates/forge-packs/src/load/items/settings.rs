//! A rule's `settings` enforcement (spec 04.49–04.55, 04.128): its files with their formats, and its checks, each
//! given only the parameters its test takes, its message only what the test says.

use forge_core::template::Template;
use forge_core::version::Version;

use super::SetupRef;
use super::compile::Compile;
use crate::ids::{ActionId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::settings::{
    Check, Cut, DAY, Entries, Levels, ListedIn, Must, Never, OtherFile, Place, Places, Selection, SettingHole,
    SettingWord, Settings, Test, duration,
};
use crate::model::values::{DataFormat, LiteralPath};
use crate::wire::settings as ws;

/// A `settings` enforcement written at `p`; `None` when its places are refused, and without the checks that are; its
/// setup reference is checked once setups are compiled.
pub(super) fn settings(
    w: &ws::Settings,
    p: &str,
    file: &FileRef,
    setups: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Settings> {
    let mut c = Compile { file, ctx };
    let new_file_gets = w.new_file_gets.as_deref().and_then(|s| c.setup(s, ptr(p, "new_file_gets"), setups));
    let places = c.places(&w.settings, &ptr(p, "settings"));
    if w.missing_file.is_some() && w.check.iter().all(|c| c.never.is_none()) {
        c.refused::<()>(ptr(p, "missing_file"), "missing_file goes with never, and no check has it (04.51)");
    }
    if w.selection.is_some() && w.check.iter().all(|c| c.only_if.is_none()) {
        c.refused::<()>(ptr(p, "selection"), "selection goes with only_if, and no check has it (04.52)");
    }
    let selection = w.selection.as_ref().map(|s| Selection {
        prefixes_in: s.prefixes_in.clone(),
        all: s.all.clone(),
        default_before: s.default_before.clone(),
    });
    let at = ptr(p, "check");
    let check = |(i, w)| c.check(w, selection.is_some(), &ptr(&at, i));
    let checks = w.check.iter().enumerate().filter_map(check).collect();
    Some(Settings { places: places?, missing_is_empty: w.missing_file.is_some(), new_file_gets, selection, checks })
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
        let format = self.ctx.names.engine.format_of(path);
        format.or_else(|| {
            let why = "has no format: a config-formats entry gives it by its name or extension (03.59)";
            self.refused(pointer, format!("{path} {why}"))
        })
    }

    /// The places it reads (04.50): files, the first of them that exists, or a tool's configuration files.
    fn places(&mut self, w: &ws::Places, p: &str) -> Option<Places> {
        match w {
            ws::Places::Tool(tool) => self.ctx.resolve::<ToolId>(tool, self.file, p.to_owned()).map(Places::Tool),
            ws::Places::Files(files) => self.files(files, p).map(Places::Files),
            ws::Places::FirstExisting(files) => {
                let p = ptr(p, "first_existing");
                if let Some(i) = files.iter().position(|f| !f.file.is_literal()) {
                    let why = format!("{} is a pattern: first_existing takes paths (04.50)", files[i].file);
                    return self.refused(ptr(&p, i), why);
                }
                self.files(files, &p).map(Places::FirstExisting)
            }
        }
    }

    fn files(&mut self, files: &[ws::File], p: &str) -> Option<Vec<Place>> {
        if files.is_empty() {
            return self.refused(p, "no file is given, so nothing is read (04.50)");
        }
        let places: Vec<_> = files.iter().enumerate().map(|(i, f)| self.place(f, &ptr(p, i))).collect();
        places.into_iter().collect()
    }

    fn place(&mut self, f: &ws::File, p: &str) -> Option<Place> {
        let format = self.format(f.file.as_str(), p)?;
        // an INI file's section is one name
        if let Some(key) = f.key.as_ref().filter(|k| format == DataFormat::Ini && k.segments().len() > 1) {
            let why = format!("{} is an INI file: its key is one section's name, not {key} (04.50)", f.file);
            return self.refused(ptr(p, "key"), why);
        }
        Some(Place { file: f.file.clone(), format, key: f.key.clone() })
    }

    /// The other file a check reads.
    fn other(&mut self, path: &LiteralPath, pointer: String) -> Option<OtherFile> {
        Some(OtherFile { path: path.clone(), format: self.format(path.as_str(), pointer)? })
    }

    fn check(&mut self, w: &ws::Check, selection: bool, p: &str) -> Option<Check> {
        let test = match (&w.never, &w.must) {
            (Some(never), None) => self.never(never, w, p).map(Test::Never),
            (None, Some(must)) => self.must(must, w, p),
            _ => self.refused(p, "a check says never or must, one of them (04.49)"),
        };
        let fits = self.parameters(w, p) & self.cuts(w, p);
        if w.only_if.is_some() && !selection {
            return self.refused(ptr(p, "only_if"), "only_if asks what selection says, which is not given (04.52)");
        }
        let says = self.template::<SettingHole>(&w.says, ptr(p, "says"))?;
        let test = test?;
        self.said(&says, &test, w, ptr(p, "says"))?;
        let entries = Entries { cuts: w.entries.clone(), only: w.only.clone(), except: w.except.clone() };
        fits.then(|| Check {
            keys: w.key.clone(),
            when: w.when.clone(),
            test,
            says,
            entries,
            value_at: w.value_at.clone(),
        })
    }

    /// Whether every parameter given is one its test takes (04 Formats `settings`).
    fn parameters(&mut self, w: &ws::Check, p: &str) -> bool {
        let never = w.never.as_ref();
        let counts = matches!(never, Some(ws::Never::Add | ws::Never::Remove));
        let must = w.must.as_ref();
        let given = [
            ("entries", !w.entries.is_empty(), counts || matches!(must, Some(ws::Must::HaveOneOf(_)))),
            ("only", !w.only.is_empty(), counts),
            ("except", !w.except.is_empty(), counts),
            ("only_if", w.only_if.is_some(), counts),
            ("value_at", w.value_at.is_some(), never.is_some()),
            ("levels", w.levels.is_some(), matches!(never, Some(ws::Never::Lower))),
            ("missing", w.missing.is_some(), must.is_some_and(|m| !matches!(m, ws::Must::BeSet))),
            ("unit", !w.unit.is_empty(), matches!(must, Some(ws::Must::AtLeast(least)) if duration(least).is_some())),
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
        let refused = w.entries.contains(&Cut::Matches) && (w.entries.len() > 1 || w.only.is_empty());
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
        let only_if = |this: &mut Self, takes, words| match w.only_if {
            Some(given) if given != takes => this.refused(ptr(p, "only_if"), words),
            given => Some(given.is_some()),
        };
        Some(match never {
            ws::Never::Add => Never::Add {
                selected: only_if(self, ws::OnlyIf::WasSelected, "never: add takes only_if: was_selected (04.52)")?,
            },
            ws::Never::Remove => Never::Remove {
                selected: only_if(
                    self,
                    ws::OnlyIf::NoLongerSelected,
                    "never: remove takes only_if: no_longer_selected (04.52)",
                )?,
            },
            ws::Never::Change => Never::Change,
            ws::Never::AddOrChange => Never::AddOrChange,
            ws::Never::Lower => Never::Lower(self.levels(w, p)?),
            ws::Never::LowerOrRemove => Never::LowerOrRemove,
            ws::Never::RaiseOrRemoveLimit => Never::RaiseOrRemoveLimit,
            ws::Never::TurnOffOrRemove => Never::TurnOffOrRemove,
            ws::Never::Become(ws::Become::One(values)) => Never::Become(values.clone()),
            ws::Never::Become(ws::Become::Not(values)) => Never::BecomeOther(values.clone()),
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
                let pointer = ptr(&ptr(&ptr(p, "must"), "be_in_range_of"), "file");
                Must::BeInRangeOf { file: self.other(&range.file, pointer)?, keys: range.key.clone() }
            }
            ws::Must::SameMajorAs(ws::SameMajor::EachOther) => Must::SameMajorAs(None),
            ws::Must::SameMajorAs(ws::SameMajor::Keys(keys)) => Must::SameMajorAs(Some(keys.clone())),
        };
        Some(Test::Must { must, missing_fails })
    }

    /// `at_least`: a duration, with the `unit` its setting writes it in, or a version, which may name its program.
    fn at_least(&mut self, least: &str, w: &ws::Check, p: &str) -> Option<Must> {
        let pointer = ptr(&ptr(p, "must"), "at_least");
        let Some(seconds) = duration(least) else {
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
        if seconds < 1.0 {
            return self.refused(pointer, format!("{least} is under a second, the least a duration asks for"));
        }
        let mut units = w.unit.iter().filter_map(|unit| match unit {
            ws::Unit::Days => Some(DAY),
            ws::Unit::Minutes => Some(60),
            ws::Unit::Seconds => Some(1),
            ws::Unit::Text => None,
        });
        let (unit, other) = (units.next(), units.next());
        if w.unit.is_empty() || other.is_some() {
            let why = "a duration takes unit: days, minutes or seconds for a number, text, or both (04.53)";
            return self.refused(ptr(p, "unit"), why);
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number of seconds")]
        let seconds = seconds as u64;
        Some(Must::LastAtLeast { seconds, unit, text: w.unit.contains(&ws::Unit::Text) })
    }

    /// The names a check is about, which a wildcard of its key matches.
    fn listed_in(&mut self, l: &ws::ListedIn, w: &ws::Check, p: &str) -> Option<ListedIn> {
        if !w.key.iter().all(|k| k.is_wild()) {
            return self.refused(p, "listed_in is about the names a wildcard of key matches, and it has none (04.128)");
        }
        let file = self.other(&l.file, ptr(p, "file"))?;
        Some(ListedIn { file, keys: l.key.clone(), every_package: l.every_package, unless: l.unless.clone() })
    }
}

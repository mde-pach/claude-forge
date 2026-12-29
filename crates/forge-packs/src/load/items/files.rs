//! What a rule asks of files (spec 04.56–04.66), and the file set of an entry (04.57): each compiled over the placeholders
//! of its place. What is refused is said of each entry at its own place, all of a check at once.

mod says;

use std::fmt::Display;

use forge_core::glob::Polarity;

use super::compile::{Compile, optional};
use crate::ids::LanguageId;
use crate::issues::{FileRef, ptr};
use crate::load::cond::At;
use crate::load::{Ctx, file_test};
use crate::model::file_set::{BesidePath, Change, EntryFiles, FileSet, GroupFiles, GroupPattern, Ignored, OwnPath};
use crate::model::files::{Asks, Beside, FilesCheck, Names, Need};
use crate::model::items::Phase;
use crate::model::steps::Step;
use crate::model::values::Pattern;
use crate::wire::OneOrMany;
use crate::wire::files as wf;
use says::placeholders;

/// What the entry at `p` asks of files; `None` when a part of it is refused.
pub(super) fn files(w: &wf::Files, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<FilesCheck> {
    let mut c = Compile { file, ctx };
    let entry = &w.entry;
    let grouped = entry.set.nearest.is_some();
    let default: &[Change] = if w.forbidden.is_some() { &[] } else { &MADE };
    let of = c.entry_files(entry, default, p);
    let asks = match (&w.forbidden, &w.needs, &w.beside) {
        (Some(wf::Forbidden::Always(_)), None, None) => Some(Asks::Forbidden(None)),
        (Some(wf::Forbidden::Beside(w)), None, None) => {
            let at = ptr(&ptr(&ptr(p, "forbidden"), "beside"), "first");
            c.beside_paths(&w.beside.first, &at).map(|paths| Asks::Forbidden(Some(paths)))
        }
        (None, Some(needs), None) => c.needs(needs, grouped, &ptr(p, "needs")).map(Asks::Needs),
        (None, None, Some(w)) => c.beside(w, &ptr(p, "beside")).map(Asks::Beside),
        _ => c.refused(p, "one of forbidden, needs and beside is written"),
    };
    let says = optional(entry.says.as_ref(), |says| c.says(says, &placeholders(w), ptr(p, "says")));
    let (phase, base) = (w.phase.unwrap_or(Phase::Lint), w.base.unwrap_or_default());
    let (mut of, asks) = (of?, asks?);
    if matches!(asks, Asks::Needs(_)) && of.set.change.is_empty() {
        of.set.change = MADE.to_vec();
    }
    Some(FilesCheck { phase, base, of, says: says?, asks })
}

/// What happened to a file, where nothing is written of it.
const MADE: [Change; 2] = [Change::Created, Change::Modified];

impl Compile<'_, '_> {
    /// Each of `list`, written at `pointer`, as `read` says it, those refused said at their place.
    fn each<S, T, E: Display>(
        &mut self,
        list: &[S],
        pointer: &str,
        mut read: impl FnMut(&mut Self, &S) -> Result<T, E>,
    ) -> Option<Vec<T>> {
        let mut out = Vec::new();
        for (i, written) in list.iter().enumerate() {
            match read(self, written) {
                Ok(read) => out.push(read),
                Err(why) => drop(self.refused::<()>(ptr(pointer, i), why)),
            }
        }
        (out.len() == list.len()).then_some(out)
    }

    /// A file list, whose globs may name the directory of a nearest file (`{dir}`) where there is one (`grouped`).
    fn file_list(&mut self, list: &OneOrMany<String>, grouped: bool, pointer: &str) -> Option<GroupFiles> {
        let list = list.as_slice();
        let entries = self.each(list, pointer, |c, text| {
            let entry = GroupPattern::parse(text)?;
            match entry.role() {
                Some(role) if !c.ctx.names.roles.contains(role) => Err(format!("no role {role} is loaded (02.55)")),
                _ if !grouped && entry.is_of_a_group() => {
                    Err(format!("{text}: {{dir}} is the directory of the nearest file, and no nearest is written here"))
                }
                _ => Ok(entry),
            }
        });
        if !list.iter().any(|entry| Polarity::read(entry).0 == Polarity::Include) {
            return self.refused(pointer, "no entry adds files, so the list matches none (04.7)");
        }
        entries.map(GroupFiles::from)
    }

    /// The files of an entry of `enforce`, asked for `default` where it does not say what happened to them.
    pub(super) fn entry_files(&mut self, w: &wf::Entry, default: &[Change], p: &str) -> Option<EntryFiles> {
        let set = self.set(&w.set, default, false, p).map(|set| set.with(|files| files.at("")));
        let language =
            optional(w.language.as_ref(), |name| self.ctx.resolve::<LanguageId>(name, self.file, ptr(p, "language")));
        Some(EntryFiles { set: set?, language: language? })
    }

    /// The set written at `p`, whose files are asked for `default` where it does not say what happened to them.
    fn set(&mut self, w: &wf::FileSet, default: &[Change], grouped: bool, p: &str) -> Option<FileSet<GroupFiles>> {
        let files = optional(w.files.as_ref(), |list| self.file_list(list, grouped, &ptr(p, "files")));
        let at = At { file: self.file, pointer: p.to_owned(), site: () };
        let (names, issues) = (&mut self.ctx.names, &mut self.ctx.issues);
        let holds = file_test::held(&w.held, &at, names, issues);
        let not = file_test::none_of(w.not.as_ref(), &at.sub("not"), names, issues);
        let nearest = optional(w.nearest.as_ref(), |w| file_test::nearest(w, &at.sub("nearest"), names, issues));
        let by_key = w.held.key.is_some() || w.not.iter().flat_map(OneOrMany::as_slice).any(|held| held.key.is_some());
        if let Some(list) = w.files.as_ref().filter(|_| by_key) {
            file_test::with_format(list.as_slice(), &at.sub("files"), names, issues)?;
        }
        let change = w.change.iter().flat_map(OneOrMany::as_slice).copied().collect::<Vec<_>>();
        let ignore = self.ignore(w.ignore.as_deref().unwrap_or_default(), &ptr(p, "ignore"));
        let asked = if change.is_empty() { default } else { &change };
        if w.ignore.is_some() && !asked.contains(&Change::Modified) {
            let why = "only the texts of a modified file are compared, and nothing asks for one here: \
                       write `change: modified`, or leave ignore out";
            return self.refused(ptr(p, "ignore"), why);
        }
        Some(FileSet {
            files: files?,
            holds: holds?,
            not: not?,
            change,
            ignore: ignore?,
            attribute: w.attribute.clone(),
            size_over: w.size_over,
            executable: w.executable,
            nearest: nearest?,
        })
    }

    /// What is no change of a file.
    fn ignore(&mut self, list: &[wf::Ignored], pointer: &str) -> Option<Vec<Ignored>> {
        self.each(list, pointer, |_, ignored| match ignored {
            wf::Ignored::Part(part) => Ok(Ignored::Part(part.clone())),
            wf::Ignored::Text(text) if text == "comments" => Ok(Ignored::Comments),
            wf::Ignored::Text(text) => match text.strip_prefix("re:") {
                Some(pattern) => Pattern::of_text(pattern).map(Ignored::Matches).map_err(|e| e.to_string()),
                None => Err(format!("{text:?}: what is ignored is `comments`, a pattern `re:…` or a part of the text")),
            },
        })
    }

    /// What must change too, each of these.
    fn needs(&mut self, w: &[wf::Need], grouped: bool, p: &str) -> Option<Vec<Vec<Need>>> {
        let mut out = Vec::new();
        for (i, need) in w.iter().enumerate() {
            let p = ptr(p, i);
            out.push(match need {
                wf::Need::Files(set) => self.need(set, grouped, &p).map(|need| vec![need]),
                wf::Need::Any(w) => {
                    let p = ptr(&p, "any");
                    let any: Vec<_> =
                        w.any.iter().enumerate().map(|(i, w)| self.need(w, grouped, &ptr(&p, i))).collect();
                    any.into_iter().collect()
                }
            });
        }
        out.into_iter().collect()
    }

    /// A set of files one of which must have changed, or a value of one: `key` says which value.
    fn need(&mut self, w: &wf::FileSet, grouped: bool, p: &str) -> Option<Need> {
        if w.files.is_none() {
            return self.refused(p, "a need names its files: `files`");
        }
        let mut files = self.set(w, &MADE, grouped, p)?;
        let value = files.holds.key.take();
        // another value is change enough, one taken away too
        if files.change.is_empty() && (value.is_none() || !files.ignore.is_empty()) {
            files.change = MADE.to_vec();
        }
        Some(Need { files, value })
    }

    /// The files beside another, each by its path or by its name made from the file's.
    fn beside_paths(&mut self, list: &[wf::BesidePath], pointer: &str) -> Option<Vec<BesidePath>> {
        self.each(list, pointer, |_, path| match path {
            wf::BesidePath::Path(text) => BesidePath::try_from(text.clone()),
            wf::BesidePath::Made(name) => Ok(BesidePath::Renamed(name.replace.clone())),
        })
    }

    fn beside(&mut self, w: &wf::Beside, p: &str) -> Option<Beside> {
        let (paths, every) = match (&w.first, &w.every) {
            (Some(first), None) => (self.beside_paths(first, &ptr(p, "first")), false),
            (None, Some(every)) => (self.beside_paths(every, &ptr(p, "every")), true),
            _ => return self.refused(p, "one of first and every is written"),
        };
        let content = optional(w.content.as_ref(), |content| {
            let at = At { file: self.file, pointer: ptr(p, "content"), site: () };
            file_test::text(content, &at, &mut self.ctx.names, &mut self.ctx.issues)
        });
        let names = optional(w.names.as_ref(), |names| self.names(names, &ptr(p, "names")));
        let mention = optional(w.mention.as_ref(), |text| self.template::<OwnPath>(text, ptr(p, "mention")));
        if w.mention.is_some() && w.names.is_none() {
            return self.refused(ptr(p, "mention"), "mention stands for the names of the file: write names beside it");
        }
        if every && w.content.is_none() && w.names.is_none() && w.git_ignored.is_none() {
            return self
                .refused(p, "every asks nothing by itself: write content, names or git_ignored beside it, or first");
        }
        let (content, names, mention) = (content?, names?, mention?);
        Some(Beside { paths: paths?, every, content, names, mention, git_ignored: w.git_ignored })
    }

    /// The steps of each source of names.
    fn names(&mut self, w: &wf::Names, p: &str) -> Option<Names> {
        let taken = |steps: &Vec<Step>| {
            let captures = steps.iter().any(|step| matches!(step, Step::Capture(_)));
            let why = "these steps take no name: a `capture` does";
            if captures { Ok(steps.clone()) } else { Err(why) }
        };
        match w {
            wf::Names::One(steps) => match taken(steps) {
                Ok(steps) => Some(Names(vec![steps])),
                Err(why) => self.refused(p, why),
            },
            wf::Names::First(w) => self.each(&w.first, &ptr(p, "first"), |_, steps| taken(steps)).map(Names),
        }
    }
}

//! A rule's `files` enforcement (spec 04.56–04.66): its form, its file sets and its texts, each compiled over the
//! placeholders of its place.

use forge_core::glob::{Polarity, has_wildcard};
use forge_core::pattern::{Pattern, Replacement};
use forge_core::template::{Hole, Template};

use super::compile::Compile;
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, globs};
use crate::model::file_set::{
    Attribute, Beside, BesidePath, Change, CompanionPath, FileSet, GroupFiles, Ignore, Ignored, OwnPath, own_path,
};
use crate::model::files::{
    Asks, FilesCheck, FilesForm, Forbade, Forbidden, Names, Need, Needs, PairSays, Report, Said, Says,
};
use crate::model::items::Phase;
use crate::model::steps::{End, Part, Step};
use crate::model::value_at::{Nearest, ValueAt};
use crate::model::values::FilePatterns;
use crate::wire::files as wf;

/// A `files` enforcement written at `p`; `None` when a part of it is refused.
pub(super) fn files(w: &wf::Files, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<FilesCheck> {
    let mut c = Compile { file, ctx };
    let (set, form) = match (&w.pair, &w.immutable, &w.forbidden, &w.related) {
        (Some(pair), None, None, None) => match &pair.companion {
            Some(companion) => c.companion(pair, companion, &w.says, p),
            None => c.pair(pair, &w.says, p),
        },
        (None, Some(set), None, None) => {
            let set = c.selection(set, vec![Change::Modified, Change::Deleted], &ptr(p, "immutable"));
            let says = c.says(&w.says, ptr(p, "says"));
            Some((set?, FilesForm::Unchanged(says?)))
        }
        (None, None, Some(f), None) => c.forbidden(f, &w.says, p),
        (None, None, None, Some(r)) => c.related(r, &w.says, p),
        _ => c.refused(p, "a files enforcement gives exactly one of pair, immutable, forbidden, related"),
    }?;
    Some(FilesCheck { phase: w.phase.unwrap_or(Phase::Lint), base: w.base.unwrap_or_default(), set, form })
}

/// What is no change of a file, by what `compare` leaves out.
fn ignore(w: &wf::Compare) -> Ignore {
    let line = |from: &Pattern| Ignored::Part(Part { from: from.clone(), end: End::Line });
    // a line left out starts no block
    let parts = w.skip.iter().flatten().map(line).chain(w.comments.map(|_| Ignored::Comments));
    let parts = parts.chain(w.blocks.iter().flatten().cloned().map(Ignored::Part)).collect();
    Ignore { parts, indent: w.indent.is_some(), only: w.only.clone() }
}

/// The set of `files`, as `w` narrows it.
fn narrowed<F>(files: Option<F>, change: Vec<Change>, w: &wf::Selection) -> FileSet<F> {
    let (matching, content, ignore) = (w.matching.clone(), w.content.clone(), w.compare.as_ref().map(ignore));
    FileSet { matching, content, change, ignore, ..FileSet::of(files) }
}

impl Compile<'_, '_> {
    /// The templates of a list, which has one.
    fn templates<H: Hole>(&mut self, texts: &[String], pointer: &str) -> Option<Vec<Template<H>>> {
        if texts.is_empty() {
            return self.refused(pointer, "the list is empty: nothing could be found by it");
        }
        let all: Vec<_> = texts.iter().enumerate().map(|(i, t)| self.template(t, ptr(pointer, i))).collect();
        all.into_iter().collect()
    }

    /// A message: its placeholders are its form's, or commands of the manager a loaded fact names (04.64).
    fn says<H: Hole>(&mut self, text: &str, pointer: String) -> Option<Says<H>> {
        let says: Says<H> = self.template(text, pointer.clone())?;
        for hole in says.holes() {
            let Said::Manager(m) = hole else { continue };
            self.ctx.resolve::<crate::ids::FactName>(m.fact.as_str(), self.file, pointer.clone())?;
            if !self.ctx.names.managers.contains(&m.fact) {
                let why = format!("{} is not the manager fact of an ecosystem (04.64)", m.fact);
                return self.refused(pointer, why);
            }
        }
        Some(says)
    }

    /// The file patterns of a place with no group; `None` inside: it gives none.
    fn patterns(&mut self, list: Option<&Vec<String>>, pointer: String) -> Option<Option<FilePatterns>> {
        let Some(list) = list else { return Some(None) };
        self.takes_some(list, &pointer)?;
        let compiled = GroupFiles::parse(list).and_then(|files| files.everywhere());
        match compiled.and_then(|p| globs::loaded(&p, &self.ctx.names.roles).map(|()| p)) {
            Ok(p) => Some(Some(p)),
            Err(e) => self.refused_entry(&pointer, &e),
        }
    }

    /// A list with no entry that adds files matches none (04.7).
    fn takes_some(&mut self, list: &[String], pointer: &str) -> Option<()> {
        if list.iter().any(|entry| Polarity::read(entry).0 == Polarity::Include) {
            return Some(());
        }
        self.refused(pointer, "no entry adds files, so the list matches none (04.7)")
    }

    fn selection(&mut self, w: &wf::Selection, change: Vec<Change>, p: &str) -> Option<FileSet> {
        Some(narrowed(self.patterns(w.files.as_ref(), ptr(p, "files"))?, change, w))
    }

    /// A set a pair reads as a selection alone: what only a need reads is refused there (04.58).
    fn plain_set(&mut self, w: &wf::FileSet, change: Vec<Change>, p: &str) -> Option<FileSet> {
        let of_a_need = [("added", w.added.is_some()), ("key", w.key.is_some()), ("any", w.any.is_some())];
        if let Some((field, _)) = of_a_need.iter().find(|(_, given)| *given) {
            return self.refused(ptr(p, field), format!("{field} is read only in a pair's needs (04.58)"));
        }
        self.selection(&w.set, change, p)
    }

    fn pair(&mut self, w: &wf::Pair, says: &str, p: &str) -> Option<(FileSet, FilesForm)> {
        let at = ptr(p, "pair");
        let none = wf::FileSet::default();
        let side = w.changed.as_ref().unwrap_or(&none);
        let mut change = vec![Change::Created, Change::Modified];
        change.extend(side.deleted.map(|_| Change::Deleted));
        let changed = self.plain_set(side, change, &ptr(&at, "changed"));
        let needs = w.needs.iter().flatten().enumerate();
        let needs: Vec<Option<Need>> =
            needs.map(|(i, n)| self.need(n, w.group.is_some(), &ptr(&ptr(&at, "needs"), i))).collect();
        if needs.is_empty() {
            return self.refused(at, "a pair gives needs or a companion (04.58, 04.59)");
        }
        let ifs = w.if_.iter().flatten().enumerate();
        let if_: Vec<Option<FileSet>> =
            ifs.map(|(i, s)| self.plain_set(s, Vec::new(), &ptr(&ptr(&at, "if"), i))).collect();
        let nearest = match &w.group {
            Some(g) => Some(self.nearest(g, &ptr(&at, "group"))?),
            None => None,
        };
        let pointer = ptr(p, "says");
        let says = match (w.report.unwrap_or_default(), &w.group) {
            (Report::Each, None) => self.says(says, pointer).map(PairSays::File),
            (Report::Each, Some(_)) => self.says(says, pointer).map(PairSays::Group),
            (Report::Once, _) => self.says(says, pointer).map(PairSays::Once),
        };
        let needs = needs.into_iter().collect::<Option<_>>()?;
        let form = Needs { needs, if_: if_.into_iter().collect::<Option<_>>()?, says: says? };
        Some((FileSet { nearest, ..changed? }, FilesForm::Needs(form)))
    }

    /// The file whose directory groups a pair's changes: `unless` reads it.
    fn nearest(&mut self, w: &wf::Group, p: &str) -> Option<Nearest> {
        let format = match &w.unless {
            Some(_) => Some(self.ctx.format(w.nearest.as_str(), self.file, ptr(p, "nearest"))?),
            None => None,
        };
        Some(Nearest { file: w.nearest.clone(), format, key: None, not: w.unless.clone() })
    }

    /// A need, whose files may name the directory of the pair's group when it is `grouped`.
    fn need(&mut self, w: &wf::FileSet, grouped: bool, p: &str) -> Option<Need> {
        if let Some(any) = &w.any {
            let sets: Vec<_> =
                any.iter().enumerate().map(|(i, n)| self.need(n, grouped, &ptr(&ptr(p, "any"), i))).collect();
            return sets.into_iter().collect::<Option<_>>().map(Need::Any);
        }
        let pointer = ptr(p, "files");
        if let Some(key) = &w.key {
            let [path] = w.set.files.as_deref().unwrap_or_default() else {
                return self.refused(p, "key is read in the one file that files names (04.58)");
            };
            let file: Template<_> = self.template(path, ptr(&pointer, 0))?;
            if path.starts_with(['@', '!', '/']) || has_wildcard(&file.fill(|_| "".into())) {
                return self.refused(
                    ptr(&pointer, 0),
                    format!("{path}: key is read in one file, which files names by its path (04.58)"),
                );
            }
            if !grouped && file.holes().next().is_some() {
                return self.refused(pointer, format!("{path}: {{dir}} is the directory of a group (04.58)"));
            }
            let format = self.ctx.format(path, self.file, pointer)?;
            return Some(Need::Key(ValueAt { file, format, keys: vec![key.clone()] }));
        }
        let files = match w.set.files.as_ref().map(|list| GroupFiles::parse(list)).transpose() {
            Ok(files) => files,
            Err(e) => return self.refused_entry(&pointer, &e),
        };
        if let Some(list) = &w.set.files {
            self.takes_some(list, &pointer)?;
        }
        // roles are checked, and `{dir}` refused without a group, on the list as it reads at a directory
        let checked = match &files {
            Some(f) if grouped => globs::loaded(&f.at(""), &self.ctx.names.roles),
            Some(f) => f.everywhere().and_then(|f| globs::loaded(&f, &self.ctx.names.roles)),
            None => Ok(()),
        };
        if let Err(e) = checked {
            return self.refused_entry(&pointer, &e);
        }
        let change = if w.added.is_some() { vec![Change::Created] } else { vec![Change::Created, Change::Modified] };
        Some(Need::File(Box::new(narrowed(files, change, &w.set))))
    }

    fn companion(&mut self, pair: &wf::Pair, w: &wf::Companion, says: &str, p: &str) -> Option<(FileSet, FilesForm)> {
        let at = ptr(p, "pair");
        let of_needs = [
            ("needs", pair.needs.is_some()),
            ("group", pair.group.is_some()),
            ("if", pair.if_.is_some()),
            ("report", pair.report.is_some()),
        ];
        if let Some((field, _)) = of_needs.iter().find(|(_, given)| *given) {
            return self.refused(ptr(&at, field), format!("{field} is read with needs, not with a companion (04.59)"));
        }
        let none = wf::FileSet::default();
        let changed = self.plain_set(pair.changed.as_ref().unwrap_or(&none), Vec::new(), &ptr(&at, "changed"));
        let at = ptr(&at, "companion");
        let first: Option<Vec<Template<CompanionPath>>> = self.templates(&w.first, &ptr(&at, "first"));
        let unmatched = self.says(&w.unmatched, ptr(&at, "unmatched"));
        let says = self.says(says, ptr(p, "says"));
        let first = first?;
        // a companion of any file: `{file}` and `{dir}` are any path
        let anywhere = |t: &Template<CompanionPath>| {
            t.fill(|hole| match hole {
                CompanionPath::File => "**/*".into(),
                CompanionPath::Dir => "**".into(),
            })
        };
        let places = match FilePatterns::parse(&first.iter().map(anywhere).collect::<Vec<_>>()) {
            Ok(places) => places,
            Err(e) => return self.refused_entry(&ptr(&at, "first"), &e),
        };
        let paths = w.first.iter().filter_map(|t| own_path::<CompanionPath>(t).ok()).map(BesidePath::At).collect();
        let asks = Asks::Line { line: w.line.clone(), places, says: says?, unmatched: unmatched? };
        Some((changed?, FilesForm::Beside(Beside::of(paths), asks)))
    }

    fn forbidden(&mut self, w: &wf::Forbidden, says: &str, p: &str) -> Option<(FileSet, FilesForm)> {
        let at = ptr(p, "forbidden");
        let files = self.patterns(w.files.as_ref(), ptr(&at, "files"));
        if w.unignored_sibling.is_some() && w.at.is_some() {
            return self.refused(ptr(&at, "at"), "with unignored_sibling the finding is at the sibling (04.62)");
        }
        let attribute = match w.attribute.as_deref().map(Attribute::parse).transpose() {
            Ok(a) => a,
            Err(why) => return self.refused(ptr(&at, "attribute"), why),
        };
        let says: Says<Forbade> = self.says(says, ptr(p, "says"))?;
        if w.copy_of.is_none() && says.holes().any(|h| *h == Said::Form(Forbade::Original)) {
            return self.refused(ptr(p, "says"), "{original} is the file copy_of names, which is not given (04.62)");
        }
        let original = w.copy_of.as_ref().map(|copy| Beside::of(vec![BesidePath::Renamed(copy.0.clone())]));
        let unignored = w.unignored_sibling.as_ref().and_then(|name| {
            let path = own_path::<OwnPath>(&format!("{{dir}}/{}", name.as_str())).ok()?;
            Some(Beside::of(vec![BesidePath::At(path)]))
        });
        let form = Forbidden { original, unignored, at: w.at.clone(), says };
        let set = FileSet {
            content: w.content.clone(),
            change: w.added.iter().map(|_| Change::Created).collect(),
            attribute,
            size_over: w.size_over,
            ..FileSet::of(files?)
        };
        Some((set, FilesForm::Forbidden(form)))
    }

    fn related(&mut self, w: &wf::Related, says: &str, p: &str) -> Option<(FileSet, FilesForm)> {
        let at = ptr(p, "related");
        let files = self.patterns(w.files.as_ref(), ptr(&at, "files"));
        let names = self.names(&w.names, &ptr(&ptr(&at, "names"), "first"));
        let paths = self.related_files(&w.related, &ptr(&at, "related"));
        let pointer = ptr(p, "says");
        let asks = match &w.mention {
            Some(mention) => {
                let text: Option<Template<OwnPath>> = self.template(mention, ptr(&at, "mention"));
                let says = self.says(says, pointer);
                Asks::Mention { names: names?, text: text?, says: says? }
            }
            None => {
                let says = self.says(says, pointer);
                Asks::Names { names: names?, says: says? }
            }
        };
        let beside = Beside { paths: paths?, package: w.package.clone().unwrap_or_default() };
        let set = FileSet { change: vec![Change::Created, Change::Modified], ..FileSet::of(files?) };
        Some((set, FilesForm::Beside(beside, asks)))
    }

    /// The steps of each source of names. A pattern reads line by line; without one, each block says its name on its
    /// first line, by the first group of its `from`.
    fn names(&mut self, w: &wf::Names, p: &str) -> Option<Names> {
        let source = |(i, w): (usize, &wf::NameSource)| {
            let mut steps: Vec<Step> = w.within.iter().cloned().map(Step::Part).collect();
            let at = ptr(p, i);
            match (&w.within, &w.pattern) {
                (_, Some(pattern)) if pattern.group_count() > 0 => {
                    steps.push(Step::Part(Part { from: self.pattern("", &at)?, end: End::Line }));
                    steps.push(Step::Capture(pattern.clone()));
                }
                (Some(Part { from, .. }), None) if from.group_count() > 0 => {
                    if let Some(has) = &w.has {
                        steps.push(Step::Keep(self.pattern(&format!("(?m){has}"), &at)?));
                    }
                    let after_first = self.pattern(r"(?s)\n.*", &at)?;
                    steps.push(Step::Replace(Replacement::new(after_first, String::new()).ok()?));
                    steps.push(Step::Capture(self.pattern(&format!(r"\A.*?(?:{from})"), &at)?));
                }
                // no group: it names nothing
                _ => steps.push(Step::Capture(self.pattern(r"[^\s\S]", &at)?)),
            }
            Some(steps)
        };
        w.first.iter().enumerate().map(source).collect::<Vec<_>>().into_iter().collect::<Option<_>>().map(Names)
    }

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn pattern(&mut self, text: &str, pointer: &str) -> Option<Pattern> {
        Pattern::new(text).map_err(|e| self.refused::<()>(pointer, e)).ok()
    }

    fn related_files(&mut self, w: &wf::RelatedFiles, p: &str) -> Option<Vec<BesidePath>> {
        match (&w.templates, &w.files, &w.same) {
            (Some(paths), None, None) => {
                let paths = self.templates(paths, &ptr(p, "templates"))?;
                Some(paths.into_iter().map(BesidePath::At).collect())
            }
            (None, Some(files), Some(text)) => {
                let files = self.patterns(Some(files), ptr(p, "files"))?;
                Some(vec![BesidePath::Same { files: files?, text: self.template(text, ptr(p, "same"))? }])
            }
            _ => self.refused(p, "related files are templates, or files with same (04.63)"),
        }
    }
}

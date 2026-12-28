//! `forbidden` (04.62): files that may not be so, each finding at the place that says it.

use forge_core::glob::{Dialect, Glob, Polarity};
use forge_core::relpath::{ancestors, dir_of, join, within};
use forge_model::By;
use forge_packs::model::file_set::BesidePath;
use forge_packs::model::files::{FilesCheck, Per};
use forge_packs::model::items::ScopeFiles;
use forge_packs::model::values::{Anchor, FilePattern, FilePatterns};

use super::beside::Paths;
use super::sets::{Asked, Set};
use super::{Hit, Tree, finding};

/// The files of `set` that are not to be so; with `beside`, where one of its files is there. Whether any was asked.
pub(super) fn forbidden(
    tree: &Tree<'_>,
    check: &FilesCheck,
    set: &Set<'_>,
    beside: Option<&[BesidePath]>,
) -> (bool, Vec<Hit>) {
    let beside = beside.map(|paths| Paths::new(tree, paths, false));
    let asked = match beside.as_ref().filter(|b| b.may_have_changed()) {
        Some(beside) => set.asked(Some(&|f| beside.changed(f))),
        None => set.asked(None),
    };
    let any = !asked.is_empty();
    let hit = |asked: Asked<'_>| {
        let other = match &beside {
            Some(beside) => Some(beside.first(&asked.file.path)?),
            None => None,
        };
        let what = if check.of.set.change.is_empty() { None } else { set.made(&asked.file) };
        let file = asked.file.path;
        let mut hit = Hit {
            at: Some(file.clone()),
            line: asked.line,
            dir: asked.dir,
            beside: other,
            what,
            file,
            ..Hit::default()
        };
        let folds = check.of.set.is_of_places() && hit.beside.is_none() && Per::of(check.says.as_ref()) == Per::File;
        // an accepted file is none of those its directory stands for, and it stands for none where the scope holds only
        // some of its files
        if folds
            && let Some(dir) = directory(tree, check, &hit.file)
            && tree.in_scope(&dir)
            && tree.exec.accepts.holding(&finding(tree, check, &[], &hit)).is_none()
        {
            hit = Hit { at: Some(dir.clone()), file: dir, ..hit };
        }
        Some(hit)
    };
    (any, asked.into_iter().filter_map(hit).collect())
}

/// The shallowest directory above `file` that one of the set's globs names whole (`<dir>/**`), unit-relative with a `/`.
fn directory(tree: &Tree<'_>, check: &FilesCheck, file: &str) -> Option<String> {
    let scope = match &tree.of.scope.files {
        ScopeFiles::Matching(patterns) => Some(patterns),
        ScopeFiles::All => None,
    };
    let unit = tree.unit.dir.as_str();
    let globs = check.of.set.files.as_ref().or(scope).into_iter().flat_map(FilePatterns::entries);
    let globs = globs.flat_map(|entry| match entry {
        FilePattern::Glob { polarity: Polarity::Include, anchor: Anchor::Unit, glob }
        | FilePattern::Role { polarity: Polarity::Include, within: Some(glob), .. } => vec![(unit, glob)],
        FilePattern::Glob { polarity: Polarity::Include, anchor: Anchor::Repository, glob } => vec![("", glob)],
        FilePattern::Role { polarity: Polarity::Include, role, within: None } => {
            let patterns = tree.exec.engine.facts.roles().get(role).into_iter().flat_map(|r| r.patterns());
            let base = |by: By| if by == By::Unit { unit } else { "" };
            let of = patterns.map(|p| &p.pattern).filter(|p| p.polarity == Polarity::Include && p.by != By::Name);
            of.map(|p| (base(p.by), &p.glob)).collect()
        }
        FilePattern::Glob { .. } | FilePattern::Role { .. } => Vec::new(),
    });
    let whole = |(base, glob): (&str, &Glob)| {
        Some((base.to_owned(), Glob::new(glob.as_str().strip_suffix("/**")?, Dialect::Files).ok()?))
    };
    let whole: Vec<(String, Glob)> = globs.filter_map(whole).collect();
    let above: Vec<&str> = ancestors(dir_of(file)).filter(|dir| !dir.is_empty()).collect();
    let named = |dir: &&&str| {
        let Some(repo) = join(unit, dir) else { return false };
        whole.iter().any(|(base, glob)| within(base, &repo).is_some_and(|dir| glob.is_match(dir)))
    };
    above.iter().rev().find(named).map(|dir| format!("{dir}/"))
}

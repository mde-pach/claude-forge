//! The checks of settings (04.49–04.55, 04.128): the project's configuration files read by format, and the values at
//! key paths checked.
//!
//! Two kinds of check: a **`never`** compares each changed file with its base copy (04.51, 04.52); a **`must`** is
//! asked of each file now and at its base, and what fails now and did not at the base, or fails in a file the change
//! created, is the change's (04.53, 04.128). Findings are taken as they are (self-attributed, 08.48). The engine knows
//! formats, paths and tests; which files, keys and values matter is the rule's.

mod entries;
mod hit;
mod must;
mod never;
mod tree;
mod versions;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::keypath::KeyPath;
use forge_core::output::{self, Finding, Note, Severity};
use forge_core::template::Template;
use forge_packs::model::file_set::EntryFiles;
use forge_packs::model::items::ScopeFiles;
use forge_packs::model::settings::{Check, Place, Places, SettingHole, SettingWord, Settings, Test};
use forge_packs::model::support::Tool;
use forge_packs::model::values::{DataFormat, FilePatterns};
use forge_tools::config::{self, FoundConfig, Location, ProjectFiles};

use self::hit::{Hit, line, texts_at};
use self::tree::{Loaded, Side, SideFiles, Tree};
use super::files::{self, Set};
use super::{Done, Exec, Job};
use crate::change::Coverage;
use crate::outcome::{Candidate, Part, Ran, RuleRun};
use crate::tools::ToolBench;

/// One run of an enforcement over the tree.
struct Eval<'t> {
    tree: &'t Tree<'t>,
    settings: &'t Settings,
    severity: Severity,
    sources: Vec<Source>,
    findings: Vec<Finding>,
    notes: Vec<Note>,
    /// Files already said not to parse.
    broken: BTreeSet<String>,
}

/// Runs the checks of settings.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, settings: &Settings) -> Done {
    let tree = Tree { exec, job, files: files::Tree::new(exec, job.rule, &job.unit) };
    let mut eval = Eval {
        tree: &tree,
        settings,
        severity: super::rule_severity(job.rule),
        sources: sources(&tree, settings),
        findings: Vec::new(),
        notes: Vec::new(),
        broken: BTreeSet::new(),
    };
    for c in &settings.checks {
        match &c.test {
            // the full report has no base to compare with
            Test::Never(never) if !tree.exec.whole() => eval.never(c, never),
            Test::Never(_) => {}
            Test::Must { must, missing_fails } => eval.must(c, must, *missing_fails),
        }
    }
    let Eval { findings, notes, .. } = eval;
    let origin = exec.self_origin();
    let candidates: Vec<Candidate> = findings.into_iter().map(|finding| Candidate { finding, origin }).collect();
    let mut done = Done::of(RuleRun::Ran(if candidates.is_empty() { Ran::Clean } else { Ran::Found(candidates) }));
    done.notes = notes.into_iter().map(|n| n.about(&job.rule.id)).collect();
    done
}

/// Whether the change holds the config a `must` on a tool reads for the unit at `dir`, now or at the base: it may be in
/// a directory above it, out of the unit's files (04.50).
pub(crate) fn config_changed(
    settings: &Settings,
    tools: &ToolBench<'_>,
    root: &Path,
    coverage: &Coverage,
    dir: &str,
) -> bool {
    let tool = settings.unit_config().and_then(|tool| tools.catalog().tool(tool));
    tool.is_some_and(|tool| configs(tool, (root, coverage), dir).any(|found| coverage.is_changed(&found.file)))
}

/// The configurations `tool` reads for the unit at `dir`, now and at the base (06.56).
pub(crate) fn configs(
    tool: &Tool,
    (root, coverage): (&Path, &Coverage),
    dir: &str,
) -> impl Iterator<Item = FoundConfig> {
    let read = move |side| config::location(tool, &SideFiles { root, coverage, side }, dir);
    [Side::Now, Side::Base].into_iter().filter_map(read)
}

/// Whether what changed of the file at `path` is of `tool` (04.76): anything, but in a file its `config` names a key of
/// alone, what is at that key.
pub(crate) fn is_of(tool: &Tool, (root, coverage): (&Path, &Coverage), path: &str) -> bool {
    let places: Vec<&Location> =
        tool.config.iter().flat_map(|c| &c.files).filter(|l| l.anywhere.is_match(path)).collect();
    if places.is_empty() || places.iter().any(|l| l.key.is_none()) {
        return true;
    }
    let at = |side| {
        let text = SideFiles { root, coverage, side }.text(path);
        places.iter().map(|l| l.settings(text.as_deref())).collect::<Result<Vec<_>, _>>()
    };
    match (at(Side::Now), at(Side::Base)) {
        (Ok(now), Ok(was)) => now != was,
        // what does not parse is not known to be another tool's
        _ => true,
    }
}

/// A file whose settings are read.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    /// Repository-relative.
    path: String,
    format: DataFormat,
    /// The table holding the settings.
    key: Option<KeyPath>,
}

/// The files `settings` reads (04.50), each once for each table of it: every one named by its path, there or not, then
/// those a glob matches.
fn sources(tree: &Tree<'_>, settings: &Settings) -> Vec<Source> {
    match &settings.places {
        None => whole_files(tree, &settings.of),
        Some(Places::Files(files) | Places::First(files)) => tables(tree, files),
        Some(Places::Tool(tool)) => {
            let place =
                |l: &Location| Place { file: l.anywhere.clone(), format: format_of(l.format), key: l.key.clone() };
            let config = tree.exec.tools.catalog().tool(tool).and_then(|s| s.config.as_ref());
            tables(tree, &config.into_iter().flat_map(|c| &c.files).map(place).collect::<Vec<_>>())
        }
    }
}

/// The files `of` names, else the rule's scope.
fn whole_files(tree: &Tree<'_>, of: &EntryFiles) -> Vec<Source> {
    let scope = match &tree.job.rule.scope.files {
        ScopeFiles::Matching(files) => Some(files),
        ScopeFiles::All => None,
    };
    let named = of.set.files.as_ref().or(scope).into_iter().flat_map(FilePatterns::literals);
    let candidates = tree.candidates().into_iter().map(|path| tree.files.path_of(&path));
    let mut paths: Vec<String> = Vec::new();
    for path in named.chain(candidates) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let formats = tree.exec.catalog.engine();
    let source = |path: String| Source {
        format: format_of(formats.format_of(&path).ok()),
        path: tree.files.repo(&path),
        key: None,
    };
    Set::of_the_scope(&tree.files, of, &[]).take(paths).into_iter().map(source).collect()
}

/// The files `places` name: a file may hold several tables (pyproject.toml's).
fn tables(tree: &Tree<'_>, places: &[Place]) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let mut push = |path: String, p: &Place| {
        let source = Source { path, format: p.format, key: p.key.clone() };
        if !out.contains(&source) {
            out.push(source);
        }
    };
    for p in places.iter().filter(|p| p.file.is_literal()) {
        push(tree.files.repo(p.file.as_str()), p);
    }
    for path in tree.candidates() {
        let rel = tree.job.unit.relative(&path);
        for p in places.iter().filter(|p| !p.file.is_literal() && p.file.is_match(&rel)) {
            push(path.clone(), p);
        }
    }
    out
}

/// The format of a file: text where nothing says one (a module).
fn format_of(format: Option<DataFormat>) -> DataFormat {
    format.unwrap_or(DataFormat::Text)
}

/// The checks of settings of the job's rule before the job's own, which say that their files do not parse.
fn earlier<'j>(job: &Job<'j>) -> impl Iterator<Item = &'j Settings> {
    let own = if let Part::Enforcement(own) = job.part { own } else { 0 };
    job.rule.enforce.iter().take(own).filter_map(|e| e.settings())
}

impl Eval<'_> {
    /// The first file there is on `side` (`first`).
    fn first(&self, side: Side) -> Option<&Source> {
        self.sources.iter().find(|s| self.tree.side(side).is_file(&s.path))
    }

    /// A file read at its table on `side`.
    fn load(&self, side: Side, source: &Source) -> Loaded {
        self.tree.load(side, &source.path, source.format, source.key.as_ref())
    }

    /// The file `tool` reads its settings from in the unit, on a side (06.57).
    fn configured(&self, tool: &ToolId, side: Side) -> Option<Loaded> {
        let (tree, exec) = (self.tree, self.tree.exec);
        let found = config::location(exec.tools.catalog().tool(tool)?, &tree.side(side), &tree.job.unit.dir)?;
        Some(tree.load(
            side,
            &found.file,
            format_of(found.format),
            found.within.settings().as_ref().map(KeyPath::from).as_ref(),
        ))
    }

    /// A changed file that no longer parses (04.55), said once.
    fn unparsed(&mut self, l: &Loaded) {
        let Some(e) = &l.error else { return };
        let said = |s: &Settings| sources(self.tree, s).iter().any(|source| source.path == l.path);
        if !self.broken.insert(l.path.clone()) || earlier(self.tree.job).any(said) {
            return;
        }
        let first = e.lines().next().unwrap_or(e);
        self.findings.push(
            Finding::new(self.tree.job.rule.id.clone(), self.severity, format!("cannot be parsed ({first})"))
                .at(output::Location::file(l.path.clone())),
        );
    }

    /// The finding of `h` about `l` (04.55): at the key's or entry's line, the whole file when it lacks it.
    fn finding(&self, c: &Check, l: &Loaded, h: &Hit) -> Finding {
        let word = |word: &SettingWord| -> Cow<'_, str> {
            match word {
                SettingWord::File => l.path.as_str().into(),
                SettingWord::Table => l.shown_table().into(),
                SettingWord::Entry => h.entry.as_ref().map_or("", |(shown, _)| shown.as_str()).into(),
                word => h.vars.get(word).map_or("", String::as_str).into(),
            }
        };
        let fill = |says: &Template<SettingHole>| {
            says.fill(|hole| match hole {
                SettingHole::Word(w) => word(w),
                SettingHole::Captured(n) => h.caps.get(n - 1).map_or("", String::as_str).into(),
                SettingHole::EntryAt(path) => {
                    h.entry.as_ref().map_or_else(String::new, |(_, v)| texts_at(path, v)).into()
                }
            })
        };
        let message = c.says.as_ref().map_or_else(|| self.tree.job.rule.description.clone(), fill);
        let location = match line(l, h) {
            Some(n) => output::Location::line(l.path.clone(), n),
            None => output::Location::file(l.path.clone()),
        };
        Finding::new(self.tree.job.rule.id.clone(), self.severity, message).at(location)
    }
}

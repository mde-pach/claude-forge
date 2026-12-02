//! The file targets (§6.2): `pair` (files changed together, or a file and its companion),
//! `immutable` (files at the change's base that stay as they are), `forbidden` (files that do
//! not belong in the change) and `related` (names that appear in a file's related files). Each
//! names its files by globs and roles, narrowed by predicates that are deterministic facts about
//! a file: its text, a git attribute, a marker file above it, a sibling git ignores. Which files, which predicates and the text the agent reads are the
//! rule's (pack data); the engine knows only these mechanisms.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{CheckBase, CheckTarget, Rule, Stage, Target};

/// The words of the file targets.
macro_rules! vocabulary_files {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        pub enum $name {
            $($(#[$vm])* #[serde(rename = $text)] $variant),+
        }
        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
        }
    };
}

vocabulary_files!(
    /// Where a `pair` target's findings go.
    #[derive(Default)]
    PairReport {
        /// One at each changed file (each group's, pathless, with `group`).
        #[default]
        Each = "each",
        /// One, pathless, for them all (`{files}`, `{groups}`).
        Once = "once",
    }
);

impl PairReport {
    fn is_each(&self) -> bool {
        *self == PairReport::Each
    }
}

/// A file's text (its first `lines` lines, or all of it) matches a regular expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentTest {
    /// A regular expression on the file's text.
    #[schemars(length(min = 1))]
    pub pattern: String,
    /// Only the file's first lines are read (`1`: its first line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub lines: Option<u32>,
}

/// Lines from one matching `from` on that a comparison leaves out: `through` (to the line
/// matching it, that line included; `from`'s own line first), `until` (to the line before the
/// next one matching it), or `balance` (until the brackets opened from `from`'s line on close).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// A regular expression on the line the block starts at (`'^[ \t]*/\*'`).
    #[schemars(length(min = 1))]
    pub from: String,
    /// A regular expression on the block's last line, included (`'\*/'`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub through: Option<String>,
    /// A regular expression on the line after the block, not included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub until: Option<String>,
    /// Two characters: the opening and the closing bracket (`()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 2, max = 2))]
    pub balance: Option<String>,
}

/// What counts as a change of a file: its lines, without blank ones, those `skip` matches, with
/// `comments` those that are only a comment in the file's language (the builtin data
/// `comments`, by file name), and the `blocks` (a skipped line starts none); without leading
/// and trailing spaces with `indent`; with `only`, what it matches in them, match by match
/// (spaces as one). Two texts so read alike are no change.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compare {
    /// Regular expressions: lines matching one are left out (`'^[ \t]*//'`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub skip: Vec<String>,
    /// `true`: lines that are only a comment in the file's language are left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub comments: bool,
    /// Blocks of lines left out (comments, a `relations(...)` call).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// A regular expression: only what it matches in the lines is compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub only: Option<String>,
    /// `true`: lines are compared without leading and trailing spaces.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub indent: bool,
}

/// A set of files: globs and `@role`s ("!" before an exclusion), narrowed by `matching` and
/// `content`; for a `pair`'s sides, what counts as their change.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileSet {
    /// None (`changed` only): the rule's scope, the check's files. In a grouped pair's `needs`,
    /// `{dir}` is the group's directory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub files: Vec<String>,
    /// The files must also match one of these globs (a role narrowed: its SQL files).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub matching: Vec<String>,
    /// The file's text must match this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentTest>,
    /// What counts as a change of the file; any change when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<Compare>,
    /// `needs`: only a file the change created counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
    /// `changed`: a file the change deleted counts too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// `needs`: the value at this dotted key of the file (YAML, JSON or TOML, by its name)
    /// changed; a file or a value the base did not have needs nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub key: Option<String>,
    /// `needs`: one of these sets holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any: Vec<FileSet>,
}

/// A grouping of a pair's changed files: by the nearest directory at or above each holding
/// `nearest`; a group whose `nearest` file's text matches `unless` is left out, and so is a
/// file with no such directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// The file that makes a directory a group (`Chart.yaml`, `package.json`).
    #[schemars(length(min = 1))]
    pub nearest: String,
    /// A regular expression: a group whose `nearest` file's text matches it is left out (a private package).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub unless: Option<String>,
}

/// A file's companion: the first of `first` that exists (`{file}`, `{dir}`: the file's path and
/// directory), which has a line `line` matches; `unmatched` is the finding when it has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Companion {
    /// Path templates, the first that exists is the companion (`["{file}.dockerignore", "{dir}/.dockerignore"]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub first: Vec<String>,
    /// A regular expression a line of the companion must match.
    #[schemars(length(min = 1))]
    pub line: String,
    /// The finding when the companion has no such line (`{companion}` its path).
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub unmatched: String,
}

/// Files changed together (§6.2 `pair`): when files of `changed` changed (as their `compare`
/// says), each set of `needs` has a changed file too; or each file of `changed` has its
/// `companion`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PairTarget {
    /// The files whose change needs the others; none: the rule's scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<FileSet>,
    /// Changed files grouped by their nearest directory holding a file; each group is asked on its own (`{dir}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<Group>,
    /// Each set needs a changed file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<FileSet>,
    /// In place of `needs`: each changed file has its own companion file, with a matching line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<Companion>,
    /// Preconditions: each set has a file in the project (`content`'s first group is `{if}`).
    #[serde(rename = "if", default, skip_serializing_if = "Vec::is_empty")]
    pub if_: Vec<FileSet>,
    #[serde(default, skip_serializing_if = "PairReport::is_each")]
    pub report: PairReport,
    /// The finding: `{file}`, `{dir}`, `{value}`, `{files}`, `{groups}`, `{if}`; with a
    /// companion, the finding when the file has none.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// A line said once after the findings (`{if}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub hint: Option<String>,
    /// `true`: its findings are advice, at Stop only; a rule's file targets all advise or none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advise: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CheckBase>,
}

/// Files at the change's base that stay as they are (§6.2 `immutable`): a changed file of
/// `files` that the base had (and whose base copy `content` matches) is not modified (as
/// `compare` reads it) or deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImmutableTarget {
    /// Globs or roles of the files that stay as they are (`["@django-migrations"]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Vec<String>,
    /// Globs the files must also match (a role's SQL files).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub matching: Vec<String>,
    /// Asked of the base copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentTest>,
    /// What may change: the lines it leaves out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<Compare>,
    /// The finding: `{file}`, `{what}` (`modified`, `deleted`).
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// `true`: its findings are advice, at Stop only; a rule's file targets all advise or none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advise: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CheckBase>,
}

/// A file's sibling (`name`, in its directory) that git ignores, or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sibling {
    /// The sibling's file name (`.env`).
    #[schemars(length(min = 1))]
    pub name: String,
    /// `true`: the predicate holds when git ignores the sibling; `false`: when it does not.
    pub ignored: bool,
}

/// Files that do not belong in the change (§6.2 `forbidden`): each file of the change in
/// `files` for which every predicate holds; with `--all`, each project file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForbiddenTarget {
    /// None: the rule's scope, the check's files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentTest>,
    /// A git attribute set (`true`) on the file (`linguist-generated`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub attribute: Option<String>,
    /// A directory above the file holds one of these files: the finding is that directory's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub marker: Vec<String>,
    /// The file's sibling is (not) git-ignored: the finding is the sibling's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling: Option<Sibling>,
    /// A file under a directory of `files` (`<dir>/` matches) is that directory's finding, the
    /// shallowest one's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub directories: bool,
    /// When one of these changed, every project file of `files` is asked, not only the changed
    /// ones (a .gitignore that stops ignoring a sibling).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub depends_on: Vec<String>,
    /// The finding: `{file}`.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// `true`: its findings are advice, at Stop only; a rule's file targets all advise or none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advise: bool,
}

/// Where a file's names come from: the first source that applies (one with `within` applies
/// when the text has such a block; one without, always).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NameSource {
    /// Blocks of the text, as `compare` blocks are read (§6.2): the source reads only them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Block>,
    /// A regular expression on each line: its group 1 is a name, at that line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub pattern: Option<String>,
    /// Without `pattern`: each block's `from` group 1 is a name, at the block's first line, when
    /// a line of the block matches `has` (or always, without it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub has: Option<String>,
}

/// The names a file declares (§6.2 `related`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// The sources, in order: the first that applies gives the names.
    #[schemars(length(min = 1))]
    pub first: Vec<NameSource>,
    /// Only the names the file's base copy did not have (by any source, or `known`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    /// With `new`: patterns whose group 1 also names a name of the base copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub known: Vec<String>,
}

/// A file's related files: the templates' files that exist, or the project's files of `files`
/// whose `same` template reads as the file's.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Related {
    /// Path templates: `{file}`, `{dir}`, `{name}` (the file name), `{stem}` (without its last
    /// extension), `{module}` (with `package`: its path below the outermost package directory,
    /// without its extension).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub templates: Vec<String>,
    /// Globs of the candidate related files, with `same` (`["**/*.pyi"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub files: Vec<String>,
    /// A template that reads alike for the file and its related files (`{module}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub same: Option<String>,
}

/// Names that appear in related files (§6.2 `related`): each changed file of `files` (every
/// project file with `--all`) that declares names has them named in its related files: every
/// one of its names in each related file; or, with `mention`, that text in one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedTarget {
    /// Globs or roles of the files whose names are asked (`["**/*.py"]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Vec<String>,
    /// File-name globs the files also match (`!` before an exclusion).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub named: Vec<String>,
    pub names: Names,
    /// A template one related file names instead (`{stem}`): a finding at each name's line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub mention: Option<String>,
    pub related: Related,
    /// The files whose presence makes a directory a package (`{module}`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub package: Vec<String>,
    /// A related file's lines that are only a comment in its language name nothing (the
    /// builtin data `comments`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub comments: bool,
    /// With `mention`: a file is asked only where its first related file already names
    /// another file of the set in its directory that declares names (the convention is in use).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub established: bool,
    /// The finding: `{file}`, `{dir}`, `{stem}`, `{related}`; `{name}` with `mention`,
    /// `{missing}` without (one finding per related file, about the change as a whole).
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
    /// `true`: its findings are advice, at Stop only; a rule's file targets all advise or none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub advise: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
}

/// What a rule's file targets share, read once: they run as one check.
struct Common {
    advise: bool,
    stage: Stage,
    base: Option<CheckBase>,
}

fn common(t: &Target) -> Option<Common> {
    match t {
        Target::Pair(p) => Some(Common {
            advise: p.advise,
            stage: p.stage.unwrap_or(Stage::Lint),
            base: p.base,
        }),
        Target::Immutable(i) => Some(Common {
            advise: i.advise,
            stage: i.stage.unwrap_or(Stage::Lint),
            base: i.base,
        }),
        Target::Forbidden(f) => Some(Common {
            advise: f.advise,
            stage: Stage::Lint,
            base: None,
        }),
        Target::Related(r) => Some(Common {
            advise: r.advise,
            stage: r.stage.unwrap_or(Stage::Lint),
            base: None,
        }),
        _ => None,
    }
}

/// Whether the target is a file target.
pub fn is_file_target(t: &Target) -> bool {
    common(t).is_some()
}

/// Whether a rule's file targets compare the change with its base themselves, so their findings
/// are the change's as they are (§10.4): pairs and immutable files; forbidden files are
/// attributed by the checker, as findings in the files they name.
pub fn self_attributed(t: &Target) -> bool {
    matches!(
        t,
        Target::Pair(_) | Target::Immutable(_) | Target::Related(_)
    )
}

/// A glob for a template's `{file}` and `{dir}`.
pub fn template_glob(t: &str) -> String {
    t.replace("{file}", "**").replace("{dir}", "**")
}

/// The check that runs a rule's file targets (§10.5): one per rule, at the index of its first
/// file target, in their stage (`lint` by default), against their base: `forge_files`, or
/// `forge_advise forge_files` when its findings are advice. It runs when a file they are about
/// changed, or (a target naming no files: the rule's scope) when an in-scope file did.
pub fn check_of(rule: &Rule) -> Option<(usize, CheckTarget)> {
    let mut first: Option<(usize, Common)> = None;
    let mut when: Option<Vec<String>> = Some(Vec::new());
    let add = |globs: &[String], when: &mut Option<Vec<String>>| {
        if let Some(w) = when {
            for g in globs {
                if !w.contains(g) {
                    w.push(g.clone());
                }
            }
        }
    };
    for (i, t) in rule.enforce.iter().enumerate() {
        let Some(c) = common(t) else { continue };
        if first.is_none() {
            first = Some((i, c));
        }
        match t {
            Target::Pair(p) => match &p.changed {
                Some(s) if !s.files.is_empty() => {
                    add(&s.files, &mut when);
                    if let Some(c) = &p.companion {
                        let globs: Vec<String> = c.first.iter().map(|f| template_glob(f)).collect();
                        add(&globs, &mut when);
                    }
                }
                _ => when = None,
            },
            Target::Immutable(m) => add(&m.files, &mut when),
            Target::Related(r) => add(&r.files, &mut when),
            Target::Forbidden(f) if f.files.is_empty() => when = None,
            Target::Forbidden(f) => {
                add(&f.files, &mut when);
                add(&f.depends_on, &mut when);
            }
            _ => {}
        }
    }
    let (i, c) = first?;
    let run = if c.advise {
        "forge_advise forge_files"
    } else {
        "forge_files"
    };
    Some((
        i,
        CheckTarget {
            stage: c.stage,
            run: run.to_owned(),
            changed_run: None,
            fix_run: None,
            fix_lints: None,
            format_stdin: None,
            when_changed: when,
            config_files: None,
            fail_on_warnings: None,
            timeout: None,
            base: c.base,
        },
    ))
}

/// The roles a rule's file targets name (`@<role>` in their globs).
pub fn globs_of(t: &Target) -> Vec<&String> {
    fn set<'a>(s: &'a FileSet, out: &mut Vec<&'a String>) {
        out.extend(&s.files);
        for a in &s.any {
            set(a, out);
        }
    }
    let mut out = Vec::new();
    match t {
        Target::Pair(p) => {
            if let Some(c) = &p.changed {
                set(c, &mut out);
            }
            for n in p.needs.iter().chain(&p.if_) {
                set(n, &mut out);
            }
        }
        Target::Immutable(m) => out.extend(&m.files),
        Target::Forbidden(f) => out.extend(f.files.iter().chain(&f.depends_on)),
        Target::Related(r) => out.extend(r.files.iter().chain(&r.related.files)),
        _ => {}
    }
    out
}

fn regex_ok(what: &str, re: &str) -> Result<(), String> {
    regex::Regex::new(re)
        .map(|_| ())
        .map_err(|_| format!("{what}: {re} is not a regular expression"))
}

fn compare_ok(c: &Compare) -> Result<(), String> {
    for s in c.skip.iter().chain(&c.only) {
        regex_ok("compare", s)?;
    }
    for b in &c.blocks {
        regex_ok("compare block", &b.from)?;
        let ends = [b.through.is_some(), b.until.is_some(), b.balance.is_some()];
        if ends.iter().filter(|e| **e).count() != 1 {
            return Err(format!(
                "compare block {}: give one of through, until or balance",
                b.from
            ));
        }
        for e in b.through.iter().chain(&b.until) {
            regex_ok("compare block", e)?;
        }
        if let Some(p) = &b.balance
            && p.chars().count() != 2
        {
            return Err(format!(
                "compare block balance {p}: two characters, opening then closing"
            ));
        }
    }
    Ok(())
}

fn content_ok(c: &Option<ContentTest>) -> Result<(), String> {
    match c {
        Some(c) => regex_ok("content", &c.pattern),
        None => Ok(()),
    }
}

/// `{dir}` in a glob or says outside a grouped pair.
fn dir_used(texts: &[&String]) -> bool {
    texts.iter().any(|t| t.contains("{dir}"))
}

/// What is wrong with a set of a pair's `side` (`changed`, `needs`, `if`).
fn set_ok(s: &FileSet, side: &str, grouped: bool) -> Result<(), String> {
    content_ok(&s.content)?;
    if let Some(c) = &s.compare {
        compare_ok(c)?;
    }
    let not = |ok: bool, what: &str| -> Result<(), String> {
        if ok {
            Ok(())
        } else {
            Err(format!("pair {side}: {what}"))
        }
    };
    not(side == "needs" || !s.added, "added is for needs")?;
    not(side == "needs" || s.key.is_none(), "key is for needs")?;
    not(side == "needs" || s.any.is_empty(), "any is for needs")?;
    not(side == "changed" || !s.deleted, "deleted is for changed")?;
    not(
        side != "if" || s.compare.is_none(),
        "an if set has no compare",
    )?;
    not(
        side == "changed" || !s.files.is_empty() || !s.any.is_empty(),
        "a set names its files",
    )?;
    not(
        s.any.is_empty()
            || (s.files.is_empty()
                && s.matching.is_empty()
                && s.content.is_none()
                && s.compare.is_none()
                && s.key.is_none()),
        "a set with any has nothing else",
    )?;
    not(
        s.key.is_none() || (s.files.len() == 1 && !s.files[0].contains(['*', '?', '['])),
        "a set with key names one file",
    )?;
    let globs: Vec<&String> = s.files.iter().collect();
    not(grouped || !dir_used(&globs), "{dir} needs a group")?;
    for a in &s.any {
        set_ok(a, side, grouped)?;
    }
    Ok(())
}

/// What is wrong with a file target beyond its schema (§6.3).
pub fn validate(t: &Target) -> Result<(), String> {
    match t {
        Target::Pair(p) => {
            let grouped = p.group.is_some();
            if let Some(c) = &p.changed {
                set_ok(c, "changed", grouped)?;
            }
            for n in &p.needs {
                set_ok(n, "needs", grouped)?;
            }
            for n in &p.if_ {
                set_ok(n, "if", grouped)?;
            }
            if let Some(g) = &p.group
                && let Some(u) = &g.unless
            {
                regex_ok("group unless", u)?;
            }
            match (&p.companion, p.needs.is_empty()) {
                (Some(c), true) => {
                    regex_ok("companion line", &c.line)?;
                    if p.group.is_some() || !p.if_.is_empty() {
                        return Err("a pair with a companion has no group or if".into());
                    }
                    if p.changed.as_ref().is_none_or(|c| c.files.is_empty()) {
                        return Err("a pair with a companion names its changed files".into());
                    }
                }
                (None, false) => {}
                _ => return Err("a pair has needs or a companion (one of them)".into()),
            }
            if !grouped && dir_used(&[&p.says]) {
                return Err("pair says {dir} without a group".into());
            }
            Ok(())
        }
        Target::Immutable(m) => {
            content_ok(&m.content)?;
            match &m.compare {
                Some(c) => compare_ok(c),
                None => Ok(()),
            }
        }
        Target::Related(r) => related_ok(r),
        Target::Forbidden(f) => {
            content_ok(&f.content)?;
            let placed = [!f.marker.is_empty(), f.sibling.is_some(), f.directories];
            if placed.iter().filter(|p| **p).count() > 1 {
                return Err(
                    "forbidden: marker, sibling and directories each place the finding; give one"
                        .into(),
                );
            }
            if f.directories && f.files.is_empty() {
                return Err("forbidden: directories needs files".into());
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn related_ok(r: &RelatedTarget) -> Result<(), String> {
    for s in &r.names.first {
        if let Some(b) = &s.within {
            compare_ok(&Compare {
                blocks: vec![b.clone()],
                ..Compare::default()
            })?;
        }
        for p in s.pattern.iter().chain(&s.has) {
            regex_ok("names", p)?;
        }
        match (&s.within, &s.pattern, &s.has) {
            (_, Some(_), None) | (Some(_), None, _) => {}
            (_, Some(_), Some(_)) => {
                return Err("related names: has goes with a block's name, not a pattern".into());
            }
            (None, None, _) => {
                return Err("related names: a source has a pattern, or a block (within)".into());
            }
        }
    }
    for k in &r.names.known {
        regex_ok("names known", k)?;
    }
    if !r.names.new && !r.names.known.is_empty() {
        return Err("related names: known goes with new".into());
    }
    let rel = &r.related;
    match (rel.templates.is_empty(), rel.files.is_empty(), &rel.same) {
        (false, true, None) | (true, false, Some(_)) => {}
        _ => {
            return Err(
                "related: templates, or files with same (the template both read alike)".into(),
            );
        }
    }
    let texts: Vec<&String> = rel
        .templates
        .iter()
        .chain(&rel.same)
        .chain(&r.mention)
        .collect();
    if r.package.is_empty() && texts.iter().any(|t| t.contains("{module}")) {
        return Err("related: {module} needs package (the files that make a package)".into());
    }
    if r.established && r.mention.is_none() {
        return Err("related: established goes with mention".into());
    }
    Ok(())
}

/// What is wrong with a rule's file targets together: they run as one check, so they agree on
/// advice, stage, base and who attributes their findings.
pub fn validate_rule(rule: &Rule) -> Result<(), String> {
    let all: Vec<(&Target, Common)> = rule
        .enforce
        .iter()
        .filter_map(|t| common(t).map(|c| (t, c)))
        .collect();
    let Some((t0, c0)) = all.first() else {
        return Ok(());
    };
    for (t, c) in &all[1..] {
        if c.advise != c0.advise {
            return Err("a rule's file targets run as one check: all advise, or none".into());
        }
        if c.stage != c0.stage || c.base != c0.base {
            return Err("a rule's file targets run as one check: one stage and one base".into());
        }
        if self_attributed(t) != self_attributed(t0) {
            return Err(
                "a rule's forbidden targets do not go with its pair, immutable or related ones"
                    .into(),
            );
        }
    }
    Ok(())
}

/// A language's line comments (the builtin data `comments`, by language): the file names it
/// covers (globs), and what starts a line that is only a comment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentSyntax {
    pub files: Vec<String>,
    pub prefixes: Vec<String>,
}

/// The languages' line comments, from the repository's builtin data `comments`.
pub fn comment_table(repo: Option<&std::path::Path>) -> Vec<CommentSyntax> {
    let table: std::collections::BTreeMap<String, CommentSyntax> =
        crate::builtin_data::read("comments", repo).unwrap_or_default();
    table.into_values().collect()
}

/// The comment prefixes of a file, by its name: the first language of `table` whose `files`
/// match it; none when no language covers it.
pub fn comment_prefixes<'t>(table: &'t [CommentSyntax], path: &str) -> &'t [String] {
    let name = path.rsplit('/').next().unwrap_or(path);
    table
        .iter()
        .find(|c| c.files.iter().any(|g| crate::glob::glob_match(g, name)))
        .map_or(&[], |c| c.prefixes.as_slice())
}

//! A `files` enforcement (spec 04.56–04.66): its one form and the file sets it reads, every pattern, glob and text
//! compiled at load.

use std::collections::BTreeSet;

use forge_core::holes;
use forge_core::lines::Traced;
use forge_core::template::{Hole, Template};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::ids::FactName;
use crate::model::ecosystem::ManagerCommand;
use crate::model::file_set::{Beside, FileSet, GroupFiles, OfGroup, OwnPath};
use crate::model::items::{BaseRef, Phase};
use crate::model::steps::{self, Step};
use crate::model::value_at::ValueAt;
use crate::model::values::{FilePatterns, LiteralPath, Pattern};

/// A `files` enforcement.
#[derive(Debug, Clone)]
pub struct FilesCheck {
    /// The phase it runs in.
    pub(crate) phase: Phase,
    /// What it compares against.
    pub base: BaseRef,
    /// The files it is about.
    pub set: FileSet,
    /// What it asks of them.
    pub form: FilesForm,
}

/// What a `files` enforcement asks of the files of its set.
#[derive(Debug, Clone)]
pub enum FilesForm {
    /// Changing one needs another to change (`pair`).
    Needs(Needs),
    /// Files beside it hold something (`pair` with `companion`, `related`).
    Beside(Beside, Asks),
    /// It does not change (`immutable`).
    Unchanged(Says<Changed>),
    /// It does not belong in the change (`forbidden`).
    Forbidden(Forbidden),
}

impl FilesForm {
    /// Whether the form compares the change with its base (a pair, immutable files): with no base it does not
    /// apply.
    pub(crate) fn compares_with_base(&self) -> bool {
        matches!(self, FilesForm::Needs(_) | FilesForm::Beside(_, Asks::Line { .. }) | FilesForm::Unchanged(_))
    }

    /// Whether the form judges a file against the change's other files (a pair, related files): only the whole
    /// turn's change can answer it, never one edit's (09.59).
    pub fn across_files(&self) -> bool {
        matches!(self, FilesForm::Needs(_) | FilesForm::Beside(..))
    }
}

/// A placeholder of a `files` message: one its form gives (`H`), or `{managers[<fact>].<key>}` (04.64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said<H> {
    /// What the form gives.
    Form(H),
    /// A command of the package manager a fact names.
    Manager(ManagerSays),
}

/// `{managers[<fact>].<key>}`: the command `key` of the manager the unit's `fact` names, else the fact's value (04.64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerSays {
    /// The fact, an ecosystem's `manager`.
    pub fact: FactName,
    /// The command.
    pub command: ManagerCommand,
}

impl<H: Hole> Hole for Said<H> {
    fn parse(name: &str) -> Result<Said<H>, String> {
        let Some(rest) = name.strip_prefix("managers[") else {
            return H::parse(name).map(Said::Form);
        };
        let (fact, key) = rest.split_once("].").ok_or("a manager's command is {managers[<fact>].<key>} (04.64)")?;
        Ok(Said::Manager(ManagerSays {
            fact: FactName::parse(fact).map_err(|e| e.to_string())?,
            command: key.parse().map_err(|_| format!("{key} is no command of a manager: add, sync or exec (04.64)"))?,
        }))
    }
}

/// A message of a `files` form.
pub type Says<H> = Template<Said<H>>;

holes! {
    /// The message of a pair about one file (04.60).
    pub PairFile {
        /// The file.
        File,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message of a pair about one group (04.60).
    pub PairGroup {
        /// The group's directory.
        Dir,
        /// The value a need's key has now.
        Value,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message of a pair about the whole change (04.60).
    pub PairOnce {
        /// The first files, and how many more.
        Files,
        /// Every group's directory.
        Groups,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message about a file with no companion (04.59).
    pub NoCompanion {
        /// The file.
        File,
    }
    /// The message about a companion without its line (04.59).
    pub Unmatched {
        /// The file.
        File,
        /// Its companion.
        Companion,
    }
    /// The message about an immutable file (04.61).
    pub Changed {
        /// The file.
        File,
        /// `modified` or `deleted`.
        What,
    }
    /// The message about a forbidden file (04.62).
    pub Forbade {
        /// The file.
        File,
        /// The file it copies (`copy_of`).
        Original,
    }
    /// The message about the names a related file lacks (04.63).
    pub Lacking {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name without its extension.
        Stem,
        /// The related file.
        Related,
        /// The names it lacks.
        Missing,
    }
    /// The message about a name of a file no related file mentions (04.63).
    pub Unmentioned {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name without its extension.
        Stem,
        /// The first related file.
        Related,
        /// The name.
        Name,
    }
}

/// How a pair reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Report {
    /// One finding per file or group.
    #[default]
    Each,
    /// One finding for the change.
    Once,
}

/// What a changed file needs beside it (04.58, 04.60).
#[derive(Debug, Clone)]
pub struct Needs {
    /// What must change too.
    pub needs: Vec<Need>,
    /// Preconditions that must hold in the project.
    pub if_: Vec<FileSet>,
    /// What it reports, and as how many findings.
    pub says: PairSays,
}

/// What must change too.
#[derive(Debug, Clone)]
pub enum Need {
    /// Any of these.
    Any(Vec<Need>),
    /// The first value at a key of a file.
    Key(ValueAt<Template<OfGroup>>),
    /// A file of a set.
    File(Box<FileSet<GroupFiles>>),
}

/// A pair's message, by how it reports (04.60).
#[derive(Debug, Clone)]
pub enum PairSays {
    /// One finding per file.
    File(Says<PairFile>),
    /// One finding per group.
    Group(Says<PairGroup>),
    /// One finding for the change.
    Once(Says<PairOnce>),
}

/// `forbidden` (04.62).
#[derive(Debug, Clone)]
pub struct Forbidden {
    /// The file beside it that is there, which it copies.
    pub original: Option<Beside>,
    /// The file beside it that git does not ignore, there or not: the finding is at its path.
    pub unignored: Option<Beside>,
    /// Where a finding is placed; absent: at the file.
    pub at: Option<Placement>,
    /// The message.
    pub says: Says<Forbade>,
}

/// Where a `forbidden` finding is placed (04.62).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Placement {
    /// The shallowest directory every file of which is in the set.
    Directory,
    /// The shallowest directory holding one of these files.
    Marker(Vec<LiteralPath>),
}

/// What the files beside a file hold (04.59, 04.63).
#[derive(Debug, Clone)]
pub enum Asks {
    /// The first there is holds a line.
    Line {
        /// The line.
        line: Pattern,
        /// Where the file beside any file may be.
        places: FilePatterns,
        /// The message when there is none.
        says: Says<NoCompanion>,
        /// The message when it lacks the line.
        unmatched: Says<Unmatched>,
    },
    /// Each there is holds every name the file declares.
    Names {
        /// The names.
        names: Names,
        /// The message.
        says: Says<Lacking>,
    },
    /// One of them holds a mention of a file that declares names, where the first one has one of another file of the
    /// set.
    Mention {
        /// The names.
        names: Names,
        /// The mention.
        text: Template<OwnPath>,
        /// The message.
        says: Says<Unmentioned>,
    },
}

/// How a file's names are read: the sources, each in steps, the first that applies read.
#[derive(Debug, Clone)]
pub struct Names(pub(crate) Vec<Vec<Step>>);

impl Names {
    /// The names `source` gives; `None`: `text` has no such part as the source starts with.
    fn read(source: &[Step], text: &Traced) -> Option<Vec<Traced>> {
        let (parts, steps) = match source.split_first() {
            Some((Step::Part(part), steps)) => (part.of(text), steps),
            _ => (vec![text.clone()], source),
        };
        let named = |part| steps::run(steps, part).into_iter().flatten();
        (!parts.is_empty()).then(|| parts.into_iter().flat_map(named).collect())
    }

    /// The names a file declares now, by the first source that applies, each once, but those its base copy (`None`: it
    /// had none) had by any source.
    pub fn names(&self, now: &str, base: Option<&str>) -> Vec<Traced> {
        // a line of a source's pattern ends where the file's does, `\r\n` too
        let lines = |text: &str| Traced::of(&text.lines().collect::<Vec<_>>().join("\n"));
        let now = lines(now);
        let found = self.0.iter().find_map(|source| Names::read(source, &now)).unwrap_or_default();
        let then = lines(base.unwrap_or_default());
        let had = self.0.iter().filter_map(|source| Names::read(source, &then)).flatten();
        let mut seen: BTreeSet<String> = had.map(|n| n.text).collect();
        found.into_iter().filter(|n| seen.insert(n.text.clone())).collect()
    }
}

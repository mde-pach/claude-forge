//! What an enforcement asks of files (spec 04.56–04.66): that they are not there (`forbidden`), that another change comes
//! with theirs (`needs`), or what a file beside each holds (`beside`); every pattern, glob and text compiled at load.

use std::collections::BTreeSet;

use forge_core::holes;
use forge_core::lines::Traced;
use forge_core::template::{Hole, Template};

use crate::ids::{FactName, LanguageId};
use crate::model::ecosystem::ManagerCommand;
use crate::model::file_set::{BesidePath, FileSet, GroupFiles, OwnPath};
use crate::model::file_test::{Content, KeyTest};
use crate::model::items::{BaseRef, Phase};
use crate::model::steps::{self, Step};

/// What is asked of files.
#[derive(Debug, Clone)]
pub struct FilesCheck {
    /// The phase it runs in.
    pub(crate) phase: Phase,
    /// What it compares against.
    pub base: BaseRef,
    /// Of the files of the rule's scope, those it is about.
    pub set: FileSet,
    /// The language they are of.
    pub language: Option<LanguageId>,
    /// The message; absent: the rule's description.
    pub says: Option<Template<Said>>,
    /// What it asks.
    pub asks: Asks,
}

/// What is asked of each file.
#[derive(Debug, Clone)]
pub enum Asks {
    /// It is not so; with a list, where one of these files is beside it.
    Forbidden(Option<Vec<BesidePath>>),
    /// Each of these changed with it: one of its sets has a file that did.
    Needs(Vec<Vec<Need>>),
    /// A file beside it holds something.
    Beside(Beside),
}

/// What must change too.
#[derive(Debug, Clone)]
pub struct Need {
    /// The files.
    pub files: FileSet<GroupFiles>,
    /// What of them changed: their values that pass this; absent: anything.
    pub value: Option<KeyTest>,
}

/// The file beside another, and what is asked of it: with nothing asked, that it is there.
#[derive(Debug, Clone)]
pub struct Beside {
    /// How it is found.
    pub paths: Vec<BesidePath>,
    /// Whether every one there is asked, else the first.
    pub every: bool,
    /// What it holds.
    pub content: Option<Content>,
    /// The names of the file it holds, when it holds one.
    pub names: Option<Names>,
    /// What stands for the names in it: one of the paths holds it, where the first one there holds that of a file next to
    /// this one.
    pub mention: Option<Template<OwnPath>>,
    /// Whether git ignores it, there or not.
    pub git_ignored: Option<bool>,
}

impl FilesCheck {
    /// Whether it compares the change with its base: with no base it does not apply.
    pub fn compares_with_base(&self) -> bool {
        match &self.asks {
            Asks::Forbidden(_) => !self.set.change.is_empty(),
            Asks::Needs(_) => true,
            Asks::Beside(beside) => beside.git_ignored.is_none(),
        }
    }

    /// Whether another file's change can ask for it again.
    pub fn looks_elsewhere(&self) -> bool {
        self.set.nearest.is_some() || matches!(self.asks, Asks::Forbidden(Some(_)) | Asks::Beside(_))
    }

    /// Whether it judges a file against the change's other files: only the whole turn's change can answer it, never one
    /// edit's (09.59).
    pub fn across_files(&self) -> bool {
        !matches!(self.asks, Asks::Forbidden(_)) && self.compares_with_base()
    }
}

/// A placeholder of the message: what the check gives, or `{managers[<fact>].<key>}` (04.64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// What the check gives.
    Found(Found),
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

impl Hole for Said {
    fn parse(name: &str) -> Result<Said, String> {
        let Some(rest) = name.strip_prefix("managers[") else {
            return Found::parse(name).map(Said::Found);
        };
        let (fact, key) = rest.split_once("].").ok_or("a manager's command is {managers[<fact>].<key>} (04.64)")?;
        Ok(Said::Manager(ManagerSays {
            fact: FactName::parse(fact).map_err(|e| e.to_string())?,
            command: key.parse().map_err(|_| format!("{key} is no command of a manager: add, sync or exec (04.64)"))?,
        }))
    }
}

holes! {
    /// What a finding about files says of them (04.60).
    pub Found {
        /// The file.
        File,
        /// The first files, and how many more.
        Files,
        /// The directory of the nearest file.
        Dir,
        /// Every such directory.
        Groups,
        /// The value a needed key has now.
        Value,
        /// The file beside it.
        Beside,
        /// The names the file beside it lacks.
        Missing,
        /// What the change made of it.
        What,
    }
}

/// How many findings a message is said in (04.60).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Per {
    /// One for all of them.
    Change,
    /// One for the files under each nearest file.
    Group,
    /// One for each file.
    File,
}

impl Per {
    /// What `says` asks for, by what it names.
    pub fn of(says: Option<&Template<Said>>) -> Per {
        let names = |found: Found| says.is_some_and(|says| says.holes().any(|hole| *hole == Said::Found(found)));
        if names(Found::Files) || names(Found::Groups) {
            Per::Change
        } else if names(Found::Dir) {
            Per::Group
        } else {
            Per::File
        }
    }
}

/// How a file's names are read: the sources, each in steps, the first whose part is there read.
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

    /// The names a file declares, by the first source that applies.
    pub fn of(&self, text: &str) -> Vec<Traced> {
        let text = lines(text);
        self.0.iter().find_map(|source| Names::read(source, &text)).unwrap_or_default()
    }

    /// Of `names`, those a file's base copy (`None`: it had none) had by no source, each once.
    pub fn new_in<'n>(&self, names: &'n [Traced], base: Option<&str>) -> Vec<&'n Traced> {
        let then = lines(base.unwrap_or_default());
        let had = self.0.iter().filter_map(|source| Names::read(source, &then)).flatten();
        let mut seen: BTreeSet<String> = had.map(|n| n.text).collect();
        names.iter().filter(|n| seen.insert(n.text.clone())).collect()
    }
}

/// A line of a source's pattern ends where the file's does, `\r\n` too.
fn lines(text: &str) -> Traced {
    Traced::of(&text.lines().collect::<Vec<_>>().join("\n"))
}

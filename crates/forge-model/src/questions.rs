//! The questions a computation asked of the repository's files, with their answers (09.20). [`crate::RepoFiles`]
//! records each one as it answers it; asked again of the files as they are later, the same answers mean the
//! computation gives the same result.
//!
//! A question over the listing (which files a list of patterns holds) is recorded alone: its answer is a function of
//! the listing, the units and the vendored directories, so one evaluator ([`Walk::found`]) gives it when the answers
//! are taken and when they are checked.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::hash::Sha256Hex;
use serde::{Deserialize, Serialize};

use crate::memory::LineAnswer;
use crate::patterns::{PathPattern, PathRules, Places, Vendored, holds};

/// What a question over the listing asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Of {
    /// The files the patterns hold.
    Files,
    /// The directories holding a file, at any depth, that the patterns match as paths.
    Dirs,
    /// The topmost directories any path inside which the patterns hold.
    Whole,
}

/// A question over the listing: `of`, by the list `patterns` (each as its text), and whether the vendored directories
/// were known when it was asked.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Walk {
    of: Of,
    patterns: Vec<String>,
    vendored: bool,
}

impl Walk {
    pub(crate) fn new(of: Of, patterns: &[PathPattern], vendored: bool) -> Walk {
        Walk { of, patterns: patterns.iter().map(ToString::to_string).collect(), vendored }
    }

    /// What it finds in `listing`, in the units `asked` (every unit when `None`); `None` when a pattern does not read.
    fn found(&self, listing: &Listing<'_>, asked: Option<&BTreeSet<String>>) -> Option<Vec<String>> {
        let patterns = PathPattern::read_all(&self.patterns)?;
        let none = Vendored::default();
        let vendored = if self.vendored { listing.vendored } else { &none };
        Some(match self.of {
            Of::Files => listing
                .files
                .iter()
                .filter(|(_, unit)| asked.is_none_or(|a| a.contains(*unit)))
                .filter(|(path, unit)| holds(&patterns, vendored, unit, path))
                .map(|(path, _)| (*path).to_owned())
                .collect(),
            Of::Dirs => {
                let named = |d: &&str| holds(&patterns, &none, "", d);
                listing.dirs().into_iter().filter(named).map(str::to_owned).collect()
            }
            Of::Whole => whole(&patterns, listing.dirs()),
        })
    }
}

/// The topmost of `dirs` (sorted) any path inside which `patterns` hold: a directory is judged by a probe path inside
/// it, and every directory under one held is.
pub(crate) fn whole(patterns: &[PathPattern], dirs: BTreeSet<&str>) -> Vec<String> {
    let mut out: BTreeSet<&str> = BTreeSet::new();
    for d in dirs {
        let inside = d.match_indices('/').any(|(i, _)| out.contains(&d[..i]));
        if !inside && holds(patterns, &Vendored::default(), "", &format!("{d}/_")) {
            out.insert(d);
        }
    }
    out.into_iter().map(str::to_owned).collect()
}

/// Every directory holding one of `paths`, at any depth, the root aside.
pub(crate) fn dirs_of<'p>(paths: impl Iterator<Item = &'p str>) -> BTreeSet<&'p str> {
    paths.flat_map(|p| p.match_indices('/').map(|(i, _)| &p[..i])).collect()
}

/// The repository's files, each with its unit's directory, and the vendored directories: what questions are asked of.
struct Listing<'a> {
    files: Vec<(&'a str, &'a str)>,
    vendored: &'a Vendored,
}

impl<'a> Listing<'a> {
    fn new(paths: &'a [String], rules: &'a PathRules) -> Listing<'a> {
        let files = paths.iter().map(|p| (p.as_str(), rules.unit_dir(p))).collect();
        Listing { files, vendored: rules.vendored() }
    }

    fn dirs(&self) -> BTreeSet<&'a str> {
        dirs_of(self.files.iter().map(|(p, _)| *p))
    }
}

/// How many paths an answer names before it keeps their hash alone.
const NAMED: usize = 8;

/// The paths a question found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Found {
    /// These.
    Paths(Vec<String>),
    /// More: the hash of their list.
    Hash(String),
}

impl Found {
    fn of(paths: Vec<String>) -> Found {
        if paths.len() <= NAMED { Found::Paths(paths) } else { Found::Hash(hash_of(&paths)) }
    }
}

/// The hash of a list of paths.
pub(crate) fn hash_of(paths: &[String]) -> String {
    Sha256Hex::of_bytes(paths.join("\n").as_bytes()).as_str().to_owned()
}

/// A question over the listing, where it was asked and what it found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Walked {
    #[serde(flatten)]
    walk: Walk,
    /// The units it was asked in; every unit when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<BTreeSet<String>>,
    found: Found,
}

/// What was asked, as it is recorded.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asked {
    pub(crate) reads: BTreeMap<String, Option<String>>,
    pub(crate) lines: BTreeMap<String, BTreeMap<String, LineAnswer>>,
    pub(crate) on_disk: BTreeMap<String, bool>,
    pub(crate) listed: BTreeMap<String, bool>,
    /// The directories of the inner repositories, when they were asked for.
    pub(crate) inner: Option<Vec<String>>,
    /// Each question over the listing, with the units it was asked in (`None`: everywhere).
    walks: BTreeMap<Walk, Option<BTreeSet<String>>>,
}

impl Asked {
    /// Records `walk`, asked in `unit` (everywhere when `None`).
    pub(crate) fn walk(&mut self, walk: Walk, unit: Option<&str>) {
        let units = self.walks.entry(walk).or_insert_with(|| Some(BTreeSet::new()));
        match (unit, units) {
            (None, units) => *units = None,
            (Some(u), Some(units)) => {
                units.insert(u.to_owned());
            }
            (Some(_), None) => {}
        }
    }

    /// The questions with their answers over `paths`, under `rules`.
    pub(crate) fn answers(&self, paths: &[String], rules: &PathRules) -> Answers {
        let listing = Listing::new(paths, rules);
        let every = |units: &BTreeSet<String>| units.len() == rules.units().len();
        let walks = self.walks.iter().filter_map(|(walk, units)| {
            let units = units.as_ref().filter(|u| !every(u)).cloned();
            Some(Walked { found: Found::of(walk.found(&listing, units.as_ref())?), walk: walk.clone(), units })
        });
        Answers {
            reads: self.reads.clone(),
            lines: self.lines.clone(),
            on_disk: self.on_disk.clone(),
            listed: self.listed.clone(),
            inner: self.inner.clone(),
            walks: walks.collect(),
        }
    }
}

/// The questions a computation asked of the repository's files, with their answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers {
    /// Each file read whole, with the hash of the text read (`None`: it could not be read).
    pub(crate) reads: BTreeMap<String, Option<String>>,
    /// By pattern (as written), each file asked for its first matching line, and the answer.
    pub(crate) lines: BTreeMap<String, BTreeMap<String, LineAnswer>>,
    /// Each path asked whether it is a file on disk, listed or not.
    pub(crate) on_disk: BTreeMap<String, bool>,
    /// Each path asked whether it is a repository file.
    pub(crate) listed: BTreeMap<String, bool>,
    /// The directories of the inner repositories, when they were asked for.
    pub(crate) inner: Option<Vec<String>>,
    /// Each question over the whole listing.
    walks: Vec<Walked>,
}

impl Answers {
    /// Whether the questions over the listing find in `paths` what they found, under the `rules` they gave.
    pub(crate) fn same_walks(&self, paths: &[String], rules: &PathRules) -> bool {
        let listing = Listing::new(paths, rules);
        self.walks
            .iter()
            .all(|w| w.walk.found(&listing, w.units.as_ref()).is_some_and(|found| Found::of(found) == w.found))
    }

    /// The key of these answers: the same while every one of them is.
    pub fn key(&self) -> String {
        Sha256Hex::of_bytes(&serde_json::to_vec(self).unwrap_or_default()).as_str().to_owned()
    }
}

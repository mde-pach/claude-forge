//! What a tool call does to the files it names: the one answer the policies, the behaviours' matchers, the internals
//! refusal and the reviewer's gate read (spec 04.97, 04.123, 09.42, 09.90).

use std::borrow::Cow;

use forge_packs::model::permission::FileTool;

use crate::line::Line;

/// What a call does to a file it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// It reads it.
    Reads,
    /// It changes it.
    Changes,
    /// It may do either: a command its model does not say only reads, a server's tool its tool file does not declare.
    Unknown,
}

impl Touch {
    /// Whether it may change the file.
    pub fn may_change(self) -> bool {
        self != Touch::Reads
    }
}

/// A file a call names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touched<'a> {
    /// Its path as the call names it, relative to the directory the call is made from.
    pub path: Cow<'a, str>,
    /// What the call does to it.
    pub touch: Touch,
}

/// What a tool call does.
#[derive(Debug, Clone)]
pub enum Act<'a> {
    /// Runs a command line (the shell tool), parsed: each command holds the files it names.
    Command(&'a Line),
    /// Reads or edits these files: a file tool, or a server's tool declared as one (04.97).
    Files(FileTool, Vec<Cow<'a, str>>),
    /// May read or change these files: a server's tool not declared as one that reads or edits (04.97).
    Undeclared(Vec<Cow<'a, str>>),
    /// Anything else, with its specifier argument when it has one (a permission case's `Tool(<argument>)`, 04.126).
    Other(Option<&'a str>),
}

impl Act<'_> {
    /// The files the call names, and what it does to each.
    pub fn files(&self) -> Vec<Touched<'_>> {
        match self {
            Act::Command(line) => {
                let files = line.commands.iter().flat_map(|c| &c.files);
                files.map(|f| Touched { path: Cow::Borrowed(&f.path), touch: f.touch }).collect()
            }
            Act::Files(tool, paths) => all(paths, if tool.edits() { Touch::Changes } else { Touch::Reads }),
            Act::Undeclared(paths) => all(paths, Touch::Unknown),
            Act::Other(_) => Vec::new(),
        }
    }
}

/// Each of `paths`, touched the same way.
fn all<'p>(paths: &'p [Cow<'_, str>], touch: Touch) -> Vec<Touched<'p>> {
    paths.iter().map(|p| Touched { path: Cow::Borrowed(p), touch }).collect()
}

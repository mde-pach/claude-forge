//! What a tool call does to the files it names: the one answer the policies, the calls they count, the internals
//! refusal, the reviewer's gate and what follows an edit read (spec 04.96, 04.97, 04.123, 09.42, 09.90).

use std::path::{Path, PathBuf};

use forge_core::relpath::{named, normalize_lexically};
use forge_packs::model::permission::FileTool;

use crate::line::{Line, Start};

/// What a call does to a file it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// It reads it.
    Reads,
    /// It changes it.
    Changes,
    /// It writes it whole, whatever it held.
    Writes,
    /// It may do any of these: a command its model does not say only reads, a server's tool its tool file does not
    /// declare.
    Unknown,
}

impl Touch {
    /// Whether it may change the file.
    pub fn may_change(self) -> bool {
        self != Touch::Reads
    }

    /// Whether it may read the file.
    pub fn may_read(self) -> bool {
        matches!(self, Touch::Reads | Touch::Unknown)
    }

    /// What a file tool does to the file it names.
    fn of(tool: FileTool) -> Touch {
        match tool {
            FileTool::Read | FileTool::Grep | FileTool::Glob => Touch::Reads,
            FileTool::Edit | FileTool::NotebookEdit => Touch::Changes,
            FileTool::Write => Touch::Writes,
        }
    }
}

/// How a call names a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// As the file it acts on: a tool's path, a redirection's target, the output its command's model names.
    File,
    /// As a word of a command, which may be no file.
    Word,
}

/// A file a call names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// As the call names it.
    pub written: String,
    /// What the call does to it.
    pub touch: Touch,
    /// How it is named.
    pub named: Named,
    /// The paths it may be (absolute, normalised), the likeliest first: from each directory the command may run in;
    /// then the same once symbolic links are followed ([`Act::followed`]).
    pub places: Vec<PathBuf>,
    /// The end of its path, when the directory it is in is not known (`$(…)/a.lock`, `a.lock` after `cd -`): it may be
    /// any file whose path ends so.
    pub ends: Option<PathBuf>,
    /// The simple command naming it, by index in the line's.
    pub(crate) command: usize,
}

impl File {
    /// The file a tool names, from where the call is made.
    pub fn of_tool(written: &str, touch: Touch, start: &Start) -> File {
        let place = named(written, &start.cwd, start.home.as_deref());
        File { written: written.to_owned(), touch, named: Named::File, places: vec![place], ends: None, command: 0 }
    }

    /// Whether it may be the file at `path` (absolute, normalised).
    pub fn may_be(&self, path: &Path) -> bool {
        self.places.iter().any(|p| p == path) || self.ends.as_ref().is_some_and(|end| path.ends_with(end))
    }
}

/// The end of the path `written` names in a directory not known: what follows its last expansion, or all of it.
pub(crate) fn end_of(written: &str) -> Option<PathBuf> {
    let known = match written.rfind(['$', '`', ')', '}']) {
        Some(at) => written[at..].split_once('/')?.1,
        None => written,
    };
    let inside = normalize_lexically(Path::new(known));
    let end: PathBuf = inside.components().filter(|c| matches!(c, std::path::Component::Normal(_))).collect();
    (!end.as_os_str().is_empty()).then_some(end)
}

/// What makes a call.
#[derive(Debug, Clone, Copy)]
pub enum Deed<'a> {
    /// The shell tool, with its command line parsed.
    Command(&'a Line),
    /// A file tool.
    Tool(FileTool),
    /// A server's tool, as the file tool it stands for; `None`: its tool file does not say, it may read or change the
    /// files it names (04.97).
    Served(Option<FileTool>),
    /// Anything else, with its specifier argument when it has one (a permission case's `Tool(<argument>)`, 04.126).
    Other(Option<&'a str>),
}

/// What a tool call does.
#[derive(Debug, Clone)]
pub struct Act<'a> {
    /// What makes it.
    pub deed: Deed<'a>,
    /// The files it names, and what it does to each.
    pub files: Vec<File>,
}

impl<'a> Act<'a> {
    /// A command line's.
    pub fn command(line: &'a Line) -> Act<'a> {
        Act { deed: Deed::Command(line), files: line.files.clone() }
    }

    /// A file tool's on `paths`, made from `start`.
    pub fn tool<S: AsRef<str>>(tool: FileTool, paths: &[S], start: &Start) -> Act<'a> {
        Act { deed: Deed::Tool(tool), files: all(paths, Touch::of(tool), start) }
    }

    /// A server's tool's on `paths`, `start` being where the server runs.
    pub fn served<S: AsRef<str>>(tool: Option<FileTool>, paths: &[S], start: &Start) -> Act<'a> {
        Act { deed: Deed::Served(tool), files: all(paths, tool.map_or(Touch::Unknown, Touch::of), start) }
    }

    /// Any other call's.
    pub fn other(specifier: Option<&'a str>) -> Act<'a> {
        Act { deed: Deed::Other(specifier), files: Vec::new() }
    }

    /// The act with each file also where `follow` leads: its path once the symbolic links of its directory are followed,
    /// then its own (09.45).
    #[must_use]
    pub fn followed(mut self, follow: impl Fn(&Path) -> [PathBuf; 2]) -> Act<'a> {
        for file in &mut self.files {
            for led in file.places.iter().flat_map(|p| follow(p)).collect::<Vec<_>>() {
                if !file.places.contains(&led) {
                    file.places.push(led);
                }
            }
        }
        self
    }

    /// Whether it may change a file: what a file tool or a server's tool does, or what it does to a file it names.
    pub fn may_change(&self) -> bool {
        match self.deed {
            Deed::Tool(tool) | Deed::Served(Some(tool)) => tool.edits(),
            Deed::Served(None) => true,
            Deed::Command(_) | Deed::Other(_) => self.files.iter().any(|f| f.touch.may_change()),
        }
    }

    /// What it does to each file it acts on: a file tool that names none (a search of the working directory) still does
    /// what it does.
    pub(crate) fn touches(&self) -> Vec<Touch> {
        match self.deed {
            Deed::Tool(tool) | Deed::Served(Some(tool)) => vec![Touch::of(tool)],
            _ => self.files.iter().filter(|f| f.named == Named::File).map(|f| f.touch).collect(),
        }
    }
}

/// Each of `paths`, touched the same way.
fn all<S: AsRef<str>>(paths: &[S], touch: Touch, start: &Start) -> Vec<File> {
    paths.iter().map(|p| File::of_tool(p.as_ref(), touch, start)).collect()
}

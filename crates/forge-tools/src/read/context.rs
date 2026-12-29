//! The run an output is of: what ran, where, on what, and the repository's paths told from those it printed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_core::file_uri::path_of;
use forge_core::fs::written_since;
use forge_core::glob;
use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_packs::model::tool_findings::NotReady;
use forge_packs::model::values::Pattern;

use crate::ops::BoundOp;
use crate::output::{ToolOutput, strip_ansi};

/// How the URI of a file starts.
pub(super) const SCHEME: &str = "file://";

/// What reading one run's output needs to know about the run.
#[derive(Debug, Clone)]
pub struct ReadContext<'a> {
    /// The tool that ran (after substitution), for `{tool}` and the notes; `None`: a rule's shell command.
    pub tool: Option<&'a ToolId>,
    /// The repository root.
    pub root: &'a Path,
    /// Forge's copy and base directories (paths under them are the repository's).
    pub copies: &'a [PathBuf],
    /// The files whose copies the run changed, as it was given them (06.175).
    pub changed: &'a [&'a str],
    /// The run's scratch directory (paths under it are Forge's own), where a tool leaves its `report`.
    pub scratch: Option<&'a Path>,
    /// The run's working directory, when it is a unit or one of its directories, repository-relative.
    pub dir: Option<&'a str>,
    /// The file of a run on one file, repository-relative: what a finding that names none is about.
    pub file: Option<&'a str>,
    /// How the tool's failure reads (`errors`, 06.73).
    pub errors: Option<&'a Pattern>,
    /// What says that it could not judge (`not_ready`).
    pub not_ready: &'a [NotReady],
}

impl<'a> ReadContext<'a> {
    /// What a run of `bound` over the repository at `root` says itself: made nowhere, of no file, until the caller
    /// says.
    pub fn of(bound: &'a BoundOp, root: &'a Path) -> ReadContext<'a> {
        ReadContext {
            tool: Some(&bound.resolved().tool),
            root,
            copies: &[],
            changed: &[],
            scratch: None,
            dir: None,
            file: None,
            errors: bound.spec().errors.as_ref(),
            not_ready: &bound.decl().not_ready,
        }
    }
}

impl ReadContext<'_> {
    /// What ran, as a note names it.
    pub(super) fn name(&self) -> &str {
        self.tool.map_or("the shell command", ToolId::as_str)
    }

    /// A note about what ran.
    pub(super) fn note(&self, kind: NoteKind, text: String) -> Note {
        let note = Note::new(kind, text);
        match self.tool {
            Some(tool) => note.about(tool),
            None => note,
        }
    }

    /// The files `report` names that the run `out` is of wrote (06.170), each with its text: a name in its scratch
    /// directory, a path from where it ran, in the repository or in Forge's copy of it. A file named whole is there:
    /// without it, an empty text.
    pub(super) fn reports(&self, report: &str, out: &ToolOutput) -> Vec<(String, String)> {
        let dir = self.dir.unwrap_or_default();
        let from: BTreeSet<PathBuf> = match report.contains('/') {
            true => self.copies.iter().map(PathBuf::as_path).chain([self.root]).map(|tree| tree.join(dir)).collect(),
            false => self.scratch.map(Path::to_path_buf).into_iter().collect(),
        };
        let found: BTreeSet<PathBuf> = from.iter().flat_map(|dir| glob::expand(dir, report)).collect();
        let written = |file: &PathBuf| out.began.is_some_and(|began| written_since(file, began));
        let prefixes = self.prefixes();
        let read = |file: PathBuf| {
            let text = strip_ansi(&forge_core::fs::read_lossy(&file)?);
            Some((self.clean(&prefixes, &file.to_string_lossy()), text))
        };
        let read: Vec<_> = found.into_iter().filter(written).filter_map(read).collect();
        if read.is_empty() && !glob::has_wildcard(report) { vec![(report.to_owned(), String::new())] } else { read }
    }

    /// The prefixes a tool prints before paths, longest first, each with whether it is the repository's.
    pub(super) fn prefixes(&self) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        let mut add = |p: &Path, repo: bool| {
            let canonical = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            for q in [p.to_path_buf(), canonical] {
                let s = format!("{}/", q.display());
                if s.len() > 1 && !out.iter().any(|(x, _)| *x == s) {
                    out.push((s, repo));
                }
            }
        };
        for c in self.copies {
            add(c, true);
        }
        if let Some(s) = self.scratch {
            add(s, false);
        }
        add(self.root, true);
        out.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        out
    }

    /// A value without Forge's and the repository's directories (06.77).
    pub(super) fn clean(&self, prefixes: &[(String, bool)], v: &str) -> String {
        let mut v = v.to_owned();
        for (p, _) in prefixes {
            v = v.replace(p.as_str(), "");
        }
        v.trim().to_owned()
    }

    /// A path as the repository's (06.77): relative to it; relative to the run's directory when the tool printed
    /// it relative to that. One that names no file as it is written is read as a URI, without its `file://` and with
    /// its `%20` decoded. A path that names no repository path (outside it) stays as the tool printed it.
    pub(super) fn repo_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let path = self.named_path(prefixes, raw);
        if !raw.contains('%') && !raw.starts_with(SCHEME) || self.root.join(&path).exists() {
            return path;
        }
        let uri = if raw.starts_with(SCHEME) { raw.to_owned() } else { format!("{SCHEME}{raw}") };
        let read = self.named_path(prefixes, &path_of(&uri).to_string_lossy());
        if raw.starts_with(SCHEME) || self.root.join(&read).exists() { read } else { path }
    }

    fn named_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let in_repo = prefixes.iter().any(|(p, repo)| *repo && raw.starts_with(p.as_str()));
        let q = self.clean(prefixes, raw);
        let dir = if in_repo { "" } else { self.dir.unwrap_or_default() };
        forge_core::relpath::join(dir, &q).unwrap_or(q)
    }
}

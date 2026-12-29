//! The files git lists: the tracked, the untracked and the ignored ones.

use std::collections::HashSet;

use super::{GitError, GitRepo, split_nul};

/// Which files `ls-files` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// Tracked files.
    Tracked,
    /// Untracked files that are not ignored; an inner repository git does not track is listed as `<dir>/`.
    Untracked,
}

/// What a working tree holds that git does not ignore.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryFiles {
    /// The repository files (03.14): the files there, tracked or untracked. A tracked file deleted from the working
    /// tree is not one.
    pub files: Vec<String>,
    /// The directories of the inner repositories (08.5): the submodules, and the untracked repositories.
    pub inner: Vec<String>,
    /// The `files` the index holds as symbolic links.
    pub links: Vec<String>,
    /// The `files` the index does not hold as the working tree does: the untracked and the changed ones. What each is,
    /// the disk says when asked: a commit's check sets what is not staged aside.
    pub unstaged: Vec<String>,
}

/// The mode git gives a submodule's commit.
const GITLINK: &str = "160000";

/// The mode git gives a symbolic link.
const SYMLINK: &str = "120000";

/// One record of `ls-files -t --stage`.
struct Entry<'r> {
    state: &'r str,
    /// The mode the index holds it with; empty for an untracked one.
    mode: &'r str,
    path: &'r str,
}

impl Entry<'_> {
    fn read(record: &str) -> Option<Entry<'_>> {
        let (state, rest) = record.split_once(' ')?;
        let (mode, path) = match rest.split_once('\t') {
            Some((staged, path)) if state != "?" => (staged.split(' ').next().unwrap_or_default(), path),
            _ => ("", rest),
        };
        Some(Entry { state, mode, path })
    }

    fn is_repository(&self) -> bool {
        self.mode == GITLINK || self.state == "?" && self.path.ends_with('/')
    }
}

impl RepositoryFiles {
    /// Adds a path of the working tree: an inner repository, or a file, a link among them.
    fn add(&mut self, entry: &Entry<'_>) {
        if entry.is_repository() {
            self.inner.push(entry.path.trim_end_matches('/').to_owned());
            return;
        }
        if entry.mode == SYMLINK {
            self.links.push(entry.path.to_owned());
        }
        self.files.push(entry.path.to_owned());
    }
}

impl GitRepo {
    /// Repository-relative paths `ls-files` lists, limited to `pathspecs` when any; each path once, in git's order, by
    /// one git process.
    pub fn ls_files(&self, listed: Listed, pathspecs: &[&str]) -> Result<Vec<String>, GitError> {
        let mut args = vec!["ls-files", "-z"];
        args.extend_from_slice(match listed {
            Listed::Tracked => &["--cached"][..],
            Listed::Untracked => &["--others", "--exclude-standard"][..],
        });
        args.push("--");
        args.extend_from_slice(pathspecs);
        let out = self.run(&args)?;
        let mut seen = HashSet::new();
        Ok(split_nul(&out).filter(|p| seen.insert(p.clone())).collect())
    }

    /// The repository's files and its inner repositories, in git's order, by one git process.
    pub fn repository_files(&self) -> Result<RepositoryFiles, GitError> {
        // `-t` puts each path's state before it (a file deleted from the working tree is also listed, as `R`, one that
        // differs from the index as `C`), and `--stage` a tracked one's mode: `H <mode> <oid> <stage>\t<path>`,
        // `? <path>` for an untracked one
        let mut args = vec!["ls-files", "-z", "-t", "--stage", "--cached", "--others", "--deleted", "--modified"];
        args.push("--exclude-standard");
        let out = self.run(&args)?;
        let mut found = RepositoryFiles::default();
        let (mut deleted, mut seen) = (HashSet::new(), HashSet::new());
        for record in split_nul(&out) {
            let Some(entry) = Entry::read(&record) else { continue };
            if entry.state == "R" {
                deleted.insert(entry.path.to_owned());
                continue;
            }
            if entry.state != "H" {
                found.unstaged.push(entry.path.to_owned());
            }
            // a conflict lists a path once per side, a changed file once more
            if seen.insert(entry.path.to_owned()) {
                found.add(&entry);
            }
        }
        found.files.retain(|p| !deleted.contains(p));
        Ok(found)
    }

    /// The paths git ignores, a directory it ignores whole as one path.
    pub fn ignored_entries(&self) -> Result<Vec<String>, GitError> {
        let out = self.run(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])?;
        Ok(split_nul(&out).map(|p| p.trim_end_matches('/').to_owned()).collect())
    }

    /// Those of `paths` git ignores: a tracked one is not, but with `tracked`, where its patterns match it. Outside a
    /// repository, none.
    pub fn ignored(&self, paths: &[String], tracked: bool) -> HashSet<String> {
        if paths.is_empty() {
            return HashSet::new();
        }
        let asked = paths.iter().flat_map(|p| [p.as_bytes(), b"\0"]).flatten().copied().collect();
        let mut args = vec!["check-ignore", "-z", "--stdin"];
        args.extend(tracked.then_some("--no-index"));
        // it fails when none of them is ignored
        self.run_with_input(&args, asked).map(|out| split_nul(&out).collect()).unwrap_or_default()
    }

    /// The `paths` git does not ignore. Outside a repository, all of them.
    pub fn not_ignored(&self, mut paths: Vec<String>) -> Vec<String> {
        let ignored = self.ignored(&paths, false);
        paths.retain(|p| !ignored.contains(p));
        paths
    }
}

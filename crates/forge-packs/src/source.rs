//! Where pack files come from (spec 02): the bundled packs built into the binary, and the repository's `.forge/`
//! layer (project packs and project items), or a directory `forge pack validate <dir>` reads as `.forge/packs/`.
//!
//! A [`FileTree`] is only bytes by path: it reads no YAML. The loader ([`crate::Catalog::load`]) reads both trees
//! with the same wire types and the same checks (spec 01.15).

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::Arc;

use crate::issues::{FileRef, Origin};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
}

/// The directories of `.forge/` the loader reads (spec 02, Layout); `.forge/tools/` and `.forge/personal/` are
/// Forge's own outputs and are not read.
const PROJECT_DIRS: &[&str] = &["packs", "rules", "policies", "capabilities", "setups", "roles", "commands", "data"];

/// Files a desktop leaves in directories, never part of a pack.
const DESKTOP_LITTER: &[&str] = &[".DS_Store"];

/// A file's bytes: borrowed from the binary for a bundled file, shared otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Built into the binary.
    Static(&'static [u8]),
    /// Read from disk or given in memory.
    Shared(Arc<[u8]>),
}

impl Content {
    /// The bytes.
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Content::Static(b) => b,
            Content::Shared(b) => b,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TreeFile {
    pub(crate) file: FileRef,
    pub(crate) content: Content,
}

/// One tree of pack files, by path relative to its root: `packs/` for the bundled tree (`python/pack.yaml`),
/// `.forge/` for the project tree (`packs/x/pack.yaml`, `rules/x.yaml`).
#[derive(Debug, Clone)]
pub struct FileTree {
    origin: Origin,
    files: BTreeMap<String, TreeFile>,
}

impl FileTree {
    /// The bundled packs: the repository's `packs/` directory as it was when this binary was built. Each file is
    /// shown as `packs/<path>`.
    pub fn bundled() -> FileTree {
        let files = embedded::BUNDLED
            .iter()
            .map(|(rel, bytes)| {
                let file = FileRef::new(Origin::Bundled, format!("packs/{rel}"));
                ((*rel).to_owned(), TreeFile { file, content: Content::Static(bytes) })
            })
            .collect();
        FileTree { origin: Origin::Bundled, files }
    }

    /// A project tree with no file: a directory that is not a repository, or the user level.
    pub fn empty() -> FileTree {
        FileTree { origin: Origin::Project, files: BTreeMap::new() }
    }

    /// The repository's `.forge/` layer: project packs and project items, each file shown by its repository path
    /// (`.forge/rules/x.yaml`). A missing `.forge/` gives an empty tree.
    pub fn project(repo_root: &Path) -> io::Result<FileTree> {
        let forge = repo_root.join(".forge");
        let mut files = BTreeMap::new();
        for dir in PROJECT_DIRS {
            let base = forge.join(dir);
            if base.is_dir() {
                read_dir(&base, dir, &mut |rel, bytes| {
                    let file = FileRef::new(Origin::Project, format!(".forge/{rel}"));
                    files.insert(rel, TreeFile { file, content: Content::Shared(bytes.into()) });
                })?;
            }
        }
        Ok(FileTree { origin: Origin::Project, files })
    }

    /// A directory laid out as `.forge/packs/` (`forge pack validate <dir>`, 02.59), each file shown as
    /// `<shown>/<path>`.
    pub fn packs_dir(dir: &Path, shown: &str) -> io::Result<FileTree> {
        let mut files = BTreeMap::new();
        let shown = shown.trim_end_matches('/');
        read_dir(dir, "", &mut |rel, bytes| {
            let file = FileRef::new(Origin::Project, format!("{shown}/{rel}"));
            files.insert(format!("packs/{rel}"), TreeFile { file, content: Content::Shared(bytes.into()) });
        })?;
        Ok(FileTree { origin: Origin::Project, files })
    }

    /// A project tree from files in memory, by path relative to `.forge/` (a session's cached plan, a test
    /// fixture); each shown as `.forge/<path>`.
    pub fn project_from_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> FileTree {
        let files = files
            .into_iter()
            .map(|(rel, bytes)| {
                let file = FileRef::new(Origin::Project, format!(".forge/{rel}"));
                (rel, TreeFile { file, content: Content::Shared(bytes.into()) })
            })
            .collect();
        FileTree { origin: Origin::Project, files }
    }

    /// Where the tree's files come from.
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// Whether the tree holds no file.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The bytes of the file at `path` (relative to the tree's root).
    pub fn get(&self, path: &str) -> Option<&Content> {
        self.files.get(path).map(|f| &f.content)
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, &TreeFile)> {
        self.files.iter().map(|(k, v)| (k.as_str(), v))
    }
}

/// What a load reads: the bundled packs and the project's tree.
#[derive(Debug, Clone)]
pub struct Inputs {
    /// The bundled packs.
    pub bundled: FileTree,
    /// The project layer ([`FileTree::empty`] outside a repository and at user level).
    pub project: FileTree,
}

impl Inputs {
    /// The bundled packs alone.
    pub fn bundled_only() -> Inputs {
        Inputs { bundled: FileTree::bundled(), project: FileTree::empty() }
    }

    /// The bundled packs and a repository's `.forge/`.
    pub fn with_project(repo_root: &Path) -> io::Result<Inputs> {
        Ok(Inputs { bundled: FileTree::bundled(), project: FileTree::project(repo_root)? })
    }
}

fn read_dir(dir: &Path, prefix: &str, sink: &mut dyn FnMut(String, Vec<u8>)) -> io::Result<()> {
    let mut entries = std::fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if DESKTOP_LITTER.contains(&name.as_str()) {
            continue;
        }
        let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            read_dir(&entry.path(), &rel, sink)?;
        } else if kind.is_file() || kind.is_symlink() && entry.path().is_file() {
            sink(rel, std::fs::read(entry.path())?);
        }
    }
    Ok(())
}

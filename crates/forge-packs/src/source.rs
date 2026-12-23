//! Where pack files come from (spec 02): the bundled packs built into the binary, and the repository's `.forge/`
//! layer (project packs and project items), or a directory `forge pack validate <dir>` reads as `.forge/packs/`.
//!
//! A [`FileTree`] is only bytes by path: it reads no YAML. The loader ([`crate::Catalog::load`]) reads both trees
//! with the same wire types and the same checks (spec 01.15).

use crate::litter::DESKTOP_LITTER;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::Arc;

use forge_core::hash::Sha256Hex;

use crate::issues::{FileRef, Origin};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
}

/// The directories of `.forge/` the loader reads (spec 02, Layout); `.forge/tools/` and `.forge/personal/` are
/// Forge's own outputs and are not read.
pub const PROJECT_DIRS: &[&str] =
    &["packs", "rules", "policies", "capabilities", "catalogues", "setups", "roles", "commands", "data"];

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
    /// A bundled YAML file's JSON, made by the build with the same reader.
    pub(crate) json: Option<&'static [u8]>,
}

/// One tree of pack files, by path relative to its root: `packs/` for the bundled tree (`python/pack.yaml`),
/// `.forge/` for the project tree (`packs/x/pack.yaml`, `rules/x.yaml`).
#[derive(Debug, Clone)]
pub struct FileTree {
    origin: Origin,
    files: BTreeMap<String, TreeFile>,
}

impl FileTree {
    /// Every YAML file (`.yaml`, `.yml`).
    pub(crate) fn yaml_files(&self) -> impl Iterator<Item = &TreeFile> {
        self.files.iter().filter(|(path, _)| path.ends_with(".yaml") || path.ends_with(".yml")).map(|(_, f)| f)
    }

    /// The bundled packs: the repository's `packs/` directory as it was when this binary was built. Each file is
    /// shown as `packs/<path>`.
    pub fn bundled() -> FileTree {
        let files = embedded::BUNDLED
            .iter()
            .map(|(rel, bytes, json)| {
                let file = FileRef::new(Origin::Bundled, format!("packs/{rel}"));
                ((*rel).to_owned(), TreeFile { file, content: Content::Static(bytes), json: *json })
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
                    files.insert(rel, TreeFile { file, content: Content::Shared(bytes.into()), json: None });
                })?;
            }
        }
        Ok(FileTree { origin: Origin::Project, files })
    }

    /// Its files as read, each by its path and the hash of its bytes: two trees with the same lines load the same.
    pub fn digest(&self) -> String {
        let line = |(path, f): (&String, &TreeFile)| format!("{path}\t{}\n", Sha256Hex::of_bytes(f.content.as_bytes()));
        self.files.iter().map(line).collect()
    }

    /// A directory laid out as `.forge/packs/` (`forge pack validate <dir>`, 02.59), each file shown as
    /// `<shown>/<path>`.
    pub fn packs_dir(dir: &Path, shown: &str) -> io::Result<FileTree> {
        let mut files = BTreeMap::new();
        let shown = shown.trim_end_matches('/');
        read_dir(dir, "", &mut |rel, bytes| {
            let file = FileRef::new(Origin::Project, format!("{shown}/{rel}"));
            files.insert(format!("packs/{rel}"), TreeFile { file, content: Content::Shared(bytes.into()), json: None });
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
                (rel, TreeFile { file, content: Content::Shared(bytes.into()), json: None })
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
    /// Whether the bundled files get the checks that only find load issues.
    pub bundled_checks: BundledChecks,
}

/// Whether a load checks the bundled files for what can only be a load issue: each file against its kind's schema,
/// and each ast-grep rule compiling (04.22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundledChecks {
    /// Checked like the project's files (`forge pack validate`, `pack test`, `pack dump`).
    Full,
    /// Not checked: the bundled set is the binary's own and loads with no issue (02.57, which `pack validate`
    /// shows), so the commands and hooks that only use the packs skip work whose answer is known.
    Trusted,
}

impl Inputs {
    /// The bundled packs alone.
    pub fn bundled_only() -> Inputs {
        Inputs { bundled: FileTree::bundled(), project: FileTree::empty(), bundled_checks: BundledChecks::Full }
    }

    /// The bundled packs and a repository's `.forge/`.
    pub fn with_project(repo_root: &Path) -> io::Result<Inputs> {
        Ok(Inputs {
            bundled: FileTree::bundled(),
            project: FileTree::project(repo_root)?,
            bundled_checks: BundledChecks::Full,
        })
    }

    /// The same inputs, the bundled files [`BundledChecks::Trusted`].
    pub fn trusting_bundled(self) -> Inputs {
        Inputs { bundled_checks: BundledChecks::Trusted, ..self }
    }
}

impl FileRef {
    /// The file's text: a bundled file from the embedded packs, a project file from the repository at `root`
    /// (`forge explain`, `forge pack dump`); `None` when it cannot be read.
    pub fn read(&self, root: Option<&Path>) -> Option<String> {
        let bytes = match self.origin() {
            Origin::Bundled => {
                let rel = self.shown().strip_prefix("packs/")?;
                embedded::BUNDLED.iter().find(|(r, ..)| *r == rel)?.1.to_vec()
            }
            Origin::Project => std::fs::read(root?.join(self.shown())).ok()?,
        };
        Some(String::from_utf8_lossy(&bytes).into_owned())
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

//! Where pack files come from (spec 02): the bundled packs built into the binary, and the repository's `.forge/`
//! layer (project packs and project items), or a directory `forge pack validate <dir>` reads as `.forge/packs/`.
//!
//! A [`FileTree`] is only bytes by path: it reads no YAML. The loader ([`crate::Catalog::load`]) reads both trees
//! with the same wire types and the same checks (spec 01.15).

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::Arc;

use forge_core::hash::Sha256Hex;
use strum::VariantArray;

use crate::files_below::{files_below, yaml_stem};
use crate::issues::{FileRef, Origin};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
}

/// The kinds of file a pack and the project layer hold in a directory each: one file per item, a setup a directory
/// (`setups/<name>/setup.yaml` and its templates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, strum::Display, strum::VariantArray)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum ItemKind {
    Rule,
    Policy,
    Capability,
    Catalogue,
    Role,
    Tool,
    Command,
    Data,
    Setup,
}

impl ItemKind {
    /// The directory holding its files (02.34).
    pub(crate) fn dir(self) -> &'static str {
        match self {
            ItemKind::Rule => "rules",
            ItemKind::Policy => "policies",
            ItemKind::Capability => "capabilities",
            ItemKind::Catalogue => "catalogues",
            ItemKind::Role => "roles",
            ItemKind::Tool => "tools",
            ItemKind::Command => "commands",
            ItemKind::Data => "data",
            ItemKind::Setup => "setups",
        }
    }

    /// The kind whose directory is `dir`.
    pub(crate) fn of_dir(dir: &str) -> Option<ItemKind> {
        ItemKind::VARIANTS.iter().copied().find(|k| k.dir() == dir)
    }
}

/// The directories of `.forge/` the loader reads (02 Layout): its packs, and the project's own items of every kind
/// but tools. `.forge/tools/` and `.forge/personal/` are Forge's own outputs.
fn project_dirs() -> impl Iterator<Item = &'static str> {
    let kinds = ItemKind::VARIANTS.iter().filter(|k| **k != ItemKind::Tool).map(|k| k.dir());
    std::iter::once("packs").chain(kinds)
}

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

impl TreeFile {
    /// The project file at `path`, shown as `shown`.
    fn read(shown: String, path: &Path) -> io::Result<TreeFile> {
        let content = Content::Shared(std::fs::read(path)?.into());
        Ok(TreeFile { file: FileRef::new(Origin::Project, shown), content, json: None })
    }
}

/// One tree of pack files, by path relative to its root: `packs/` for the bundled tree (`python/pack.yaml`),
/// `.forge/` for the project tree (`packs/x/pack.yaml`, `rules/x.yaml`).
#[derive(Debug, Clone, Default)]
pub struct FileTree {
    files: BTreeMap<String, TreeFile>,
}

impl FileTree {
    /// What the bundled packs hold, as one hash made by the build: it changes when a file of `packs/` does.
    pub const BUNDLED_DIGEST: &str = embedded::DIGEST;

    /// Every YAML file.
    pub(crate) fn yaml_files(&self) -> impl Iterator<Item = &TreeFile> {
        self.files.iter().filter(|(path, _)| yaml_stem(path).is_some()).map(|(_, f)| f)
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
        FileTree { files }
    }

    /// A project tree with no file: a directory that is not a repository, or the user level.
    pub fn empty() -> FileTree {
        FileTree::default()
    }

    /// The repository's `.forge/` layer: project packs and project items, each file shown by its repository path
    /// (`.forge/rules/x.yaml`). A missing `.forge/` gives an empty tree.
    pub fn project(repo_root: &Path) -> io::Result<FileTree> {
        let forge = repo_root.join(".forge");
        let mut files = BTreeMap::new();
        for dir in project_dirs().filter(|dir| forge.join(dir).is_dir()) {
            for (below, path) in files_below(&forge.join(dir))? {
                let rel = format!("{dir}/{below}");
                let file = TreeFile::read(format!(".forge/{rel}"), &path)?;
                files.insert(rel, file);
            }
        }
        Ok(FileTree { files })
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
        for (rel, path) in files_below(dir)? {
            files.insert(format!("packs/{rel}"), TreeFile::read(format!("{shown}/{rel}"), &path)?);
        }
        Ok(FileTree { files })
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
        FileTree { files }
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

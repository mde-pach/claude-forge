//! Reading the files of one directory (a unit, a copy of it, an environment's package directory) through a view
//! that never leaves it: paths are relative, `/`-separated, without `..`. And the one reading of which file a module's
//! name is: Python's dotted names, TypeScript's and JavaScript's relative specifiers.

use std::path::{Component, Path, PathBuf};

use crate::error::SdkError;

/// What a directory entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A file (or a link to one).
    File,
    /// A directory (or a link to one).
    Dir,
    /// Anything else (a socket, a broken link).
    Other,
}

/// One entry of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its file name.
    pub name: String,
    /// What it is.
    pub kind: EntryKind,
}

/// A read-only view of the files under one directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileView {
    root: PathBuf,
}

impl FileView {
    /// A view of the files under `root`.
    pub fn new(root: impl Into<PathBuf>) -> FileView {
        FileView { root: root.into() }
    }

    /// The directory viewed.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The path of `rel` under the root; `""` is the root. An absolute path or one with `..` is refused.
    pub fn path(&self, rel: &str) -> Result<PathBuf, SdkError> {
        let p = Path::new(rel);
        if p.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err(SdkError::Escapes(rel.to_owned()));
        }
        Ok(self.root.join(p))
    }

    /// The text of the file `rel`; `None` when there is no such file.
    pub fn read_text(&self, rel: &str) -> Result<Option<String>, SdkError> {
        let path = self.path(rel)?;
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SdkError::Io { path, source }),
        }
    }

    /// Whether `rel` is a file.
    pub fn is_file(&self, rel: &str) -> bool {
        self.path(rel).is_ok_and(|p| p.is_file())
    }

    /// The entries of the directory `rel`, by name; none when there is no such directory.
    pub fn entries(&self, rel: &str) -> Result<Vec<Entry>, SdkError> {
        let path = self.path(rel)?;
        let rd = match std::fs::read_dir(&path) {
            Ok(rd) => rd,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                return Ok(Vec::new());
            }
            Err(source) => return Err(SdkError::Io { path, source }),
        };
        let mut out: Vec<Entry> = rd
            .flatten()
            .map(|e| {
                let p = e.path();
                let kind = if p.is_dir() {
                    EntryKind::Dir
                } else if p.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                Entry { name: e.file_name().to_string_lossy().into_owned(), kind }
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
}

/// The files the Python module `module` (dotted) may be below a directory of the import path: `a/b.py`, then the
/// package's `a/b/__init__.py`.
pub fn python_module(module: &str) -> [String; 2] {
    let path = module.replace('.', "/");
    [format!("{path}.py"), if path.is_empty() { "__init__.py".to_owned() } else { format!("{path}/__init__.py") }]
}

/// The one of `files` that is the Python module `module` (dotted), at the top or below any directory (the import
/// path is not known here: `src/`, a service's folder): the shortest path when several are.
pub fn find_python_module<'f>(files: impl IntoIterator<Item = &'f String>, module: &str) -> Option<&'f String> {
    let names = python_module(module);
    let is = |f: &str, n: &str| f.strip_suffix(n).is_some_and(|dir| dir.is_empty() || dir.ends_with('/'));
    files.into_iter().filter(|f| names.iter().any(|n| is(f, n))).min_by_key(|f| f.len())
}

/// The extensions of TypeScript and JavaScript sources, in the order a specifier without one is completed.
pub const SCRIPT_EXTENSIONS: [&str; 8] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// A TypeScript or JavaScript file's path, read by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Script<'p> {
    /// The path without its extension (`src/a` for `src/a.ts` and `src/a.d.ts`).
    pub stem: &'p str,
    /// Whether it is TypeScript.
    pub typescript: bool,
    /// Whether it only declares types (`.d.ts`, `.d.mts`, `.d.cts`).
    pub declaration: bool,
}

impl Script<'_> {
    /// `path` as a script; `None` for any other file.
    pub fn of(path: &str) -> Option<Script<'_>> {
        let (stem, ext) = path.rsplit_once('.').filter(|(_, e)| SCRIPT_EXTENSIONS.contains(e))?;
        let typescript = ext.contains("ts");
        let declared = stem.strip_suffix(".d").filter(|_| typescript && ext != "tsx");
        Some(Script { stem: declared.unwrap_or(stem), typescript, declaration: declared.is_some() })
    }
}

/// The file the relative module specifier `spec` of the script `from` names, `exists` saying which there are: the
/// TypeScript source a written JavaScript file is built from, the file as written, the path completed with an
/// extension, or a directory's `index`. `None` for a package, or when there is none.
pub fn script_import(from: &str, spec: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    if !spec.starts_with('.') {
        return None;
    }
    let path = forge_core::relpath::join(forge_core::relpath::dir_of(from), spec)?;
    let index = forge_core::relpath::join(&path, "index")?;
    let completed = |stem: &str| SCRIPT_EXTENSIONS.iter().map(|e| format!("{stem}.{e}")).find(|c| exists(c));
    let source = |s: Script<'_>| if s.typescript { None } else { completed(s.stem) };
    let written = Script::of(&path);
    written
        .and_then(source)
        .or_else(|| written.filter(|_| exists(&path)).map(|_| path.clone()))
        .or_else(|| completed(&path))
        .or_else(|| completed(&index))
}

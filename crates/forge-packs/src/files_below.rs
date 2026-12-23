//! The files of a pack directory, on disk: shared by the build script, which embeds `packs/`, and the loader, which
//! reads a repository's `.forge/`, so both take the same files.

use std::io;
use std::path::{Path, PathBuf};

/// Files a desktop leaves in directories, never part of a pack.
const DESKTOP_LITTER: &[&str] = &[".DS_Store"];

/// Every file below `dir`, by its path relative to it (`/` separators), in path order. A link to a file is a file; a
/// link to a directory is not followed.
pub(crate) fn files_below(dir: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    collect(dir, "", &mut files)?;
    files.sort();
    Ok(files)
}

fn collect(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if DESKTOP_LITTER.contains(&name.as_str()) {
            continue;
        }
        let (kind, path) = (entry.file_type()?, entry.path());
        if kind.is_dir() {
            collect(&path, &format!("{prefix}{name}/"), files)?;
        } else if kind.is_file() || path.is_file() {
            files.push((format!("{prefix}{name}"), path));
        }
    }
    Ok(())
}

/// The path of a pack's YAML file without its extension; `None` for any other file (02 Layout: `.yaml` alone).
pub(crate) fn yaml_stem(path: &str) -> Option<&str> {
    path.strip_suffix(".yaml")
}

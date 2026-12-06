//! Path normalisation, lexical only (symbolic links are never followed here).

use std::path::{Component, Path, PathBuf};

/// The repository-relative form of `path` under `root` (both absolute and normalised), or `None` when it is
/// outside. Non-UTF-8 paths are `None`.
pub fn relative_to(root: &Path, path: &Path) -> Option<String> {
    let rest = normalize_lexically(path);
    let rest = rest.strip_prefix(normalize_lexically(root)).ok()?;
    let s = rest.to_str()?;
    Some(s.to_owned())
}

/// Normalises a filesystem path lexically: drops `.`, resolves `..` against the component before it (kept when there
/// is none, as in `../x`; dropped at the root, as `/..` is `/`).
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(c),
            },
            other => out.push(other),
        }
    }
    out
}

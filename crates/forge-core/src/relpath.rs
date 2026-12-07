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

/// A `/`-separated relative path with `.` and `..` resolved (`./a/../b` is `b`); `None` when it climbs above where
/// it starts.
pub fn normalize_rel(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// A path a command or a call names, as the shell reads it, absolute and normalised: `~`, `$HOME` and `${HOME}`
/// (alone or before `/`) are `home`; any other `$` expansion, a home path without `home`, or a relative path
/// without `dir` is `None` (not known).
pub fn resolve(word: &str, dir: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let home_rest = if matches!(word, "~" | "$HOME" | "${HOME}") {
        Some("")
    } else {
        word.strip_prefix("~/").or_else(|| word.strip_prefix("$HOME/")).or_else(|| word.strip_prefix("${HOME}/"))
    };
    let p = match home_rest {
        Some(rest) => home?.join(rest),
        None if word.contains('$') => return None,
        None if word.starts_with('/') => PathBuf::from(word),
        None => dir?.join(word),
    };
    Some(normalize_lexically(&p))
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

/// The directory part of a `/`-separated relative path (`""` for a top-level one; a trailing `/` is not a part).
pub fn dir_of(path: &str) -> &str {
    path.trim_end_matches('/').rsplit_once('/').map_or("", |(d, _)| d)
}

/// `dir` and each directory above it, the top (`""`) last: where "the nearest X at or above" looks.
pub fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(dir);
    std::iter::from_fn(move || {
        let d = next?;
        next = (!d.is_empty()).then(|| dir_of(d));
        Some(d)
    })
}

/// `dir/name`, empty and `.` segments left out (`join("", "a")` and `join(".", "a")` are `a`).
pub fn join(dir: &str, name: &str) -> String {
    dir.split('/').chain(name.split('/')).filter(|s| !s.is_empty() && *s != ".").collect::<Vec<_>>().join("/")
}

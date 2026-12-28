//! Path normalisation, lexical only (symbolic links are never followed here, [`real_relative_to`] excepted).

use std::path::{Component, Path, PathBuf};

/// The repository-relative form of `path` under `root` (both absolute and normalised), or `None` when it is
/// outside. Non-UTF-8 paths are `None`.
pub fn relative_to(root: &Path, path: &Path) -> Option<String> {
    let rest = normalize_lexically(path);
    let rest = rest.strip_prefix(normalize_lexically(root)).ok()?;
    let s = rest.to_str()?;
    Some(s.to_owned())
}

/// The repository-relative form of the file `path` is once its symbolic links are followed, under `root` (a real
/// path); `None` when it is outside.
pub fn real_relative_to(root: &Path, path: &Path) -> Option<String> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    relative_to(root, &real)
}

/// A path a command or a call names, as the shell reads it, absolute and normalised: `~`, `$HOME` and `${HOME}`
/// (alone or before `/`) are `home`; any other `$` expansion, a home path without `home`, or a relative path
/// without `dir` is `None` (not known).
pub fn resolve(word: &str, dir: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let p = match below_home(word) {
        rest if rest.unwrap_or(word).contains('$') => return None,
        Some(rest) => home?.join(rest),
        None if word.starts_with('/') => PathBuf::from(word),
        None => dir?.join(word),
    };
    Some(normalize_lexically(&p))
}

/// What follows the home directory in `word`: `~`, `$HOME` or `${HOME}`, alone or before `/`.
fn below_home(word: &str) -> Option<&str> {
    let rest = ["~", "$HOME", "${HOME}"].iter().find_map(|h| word.strip_prefix(h))?;
    if rest.is_empty() { Some("") } else { rest.strip_prefix('/') }
}

/// `path` (absolute) as a text names it below the home directory: `~/…`; `None` when it is not below `home`.
pub fn tilde(path: &Path, home: &Path) -> Option<String> {
    path.strip_prefix(home).ok().map(|rest| format!("~/{}", rest.display()))
}

/// The path a call names, made from `dir`: `~`, `$HOME` and `${HOME}` are `home` (09.45); any other `$` is part of a
/// file's name (`app/$id.tsx`), as no shell reads it.
pub fn named(path: &str, dir: &Path, home: Option<&Path>) -> PathBuf {
    normalize_lexically(&match (below_home(path), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => dir.join(path),
    })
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

/// The last part of a `/`-separated path: a file's name, a command's without its directory, an id's last segment.
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The name of the file at `path` without its last extension.
pub fn stem_of(path: &str) -> &str {
    let name = name_of(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// `dir` and each directory above it, the top (`""`) last.
pub fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(dir);
    std::iter::from_fn(move || {
        let d = next?;
        next = (!d.is_empty()).then(|| dir_of(d));
        Some(d)
    })
}

/// The repository path of `rel`, written relative to the repository directory `dir` (`""`: the root): empty and
/// `.` segments left out, `..` taken against the segment before it, never a trailing `/` (`join("pkg", "")` is
/// `pkg`, `join("", "./uv.lock")` is `uv.lock`). `None` when `rel` is absolute or climbs above the repository: it
/// names no repository path.
pub fn join(dir: &str, rel: &str) -> Option<String> {
    if rel.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in dir.split('/').chain(rel.split('/')) {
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

/// Where the nearest file of one of `names` is looked for: in `dir`, then in each directory above it, by the names in
/// their order. Each place is its directory, the position of the name and the repository path; the caller says which
/// one is found, reading the side of the change it is about.
pub fn upward<'d, 'n>(dir: &'d str, names: &'n [&'n str]) -> impl Iterator<Item = (&'d str, usize, String)> {
    let here = move |d: &'d str| names.iter().enumerate().filter_map(move |(i, name)| Some((d, i, join(d, name)?)));
    ancestors(dir).flat_map(here)
}

/// `path` relative to the directory `dir` (both repository paths): `None` when it is not `dir` or below it; `""`
/// (the root) holds every path, and `dir` itself is `""`.
pub fn within<'p>(dir: &str, path: &'p str) -> Option<&'p str> {
    if dir.is_empty() {
        return Some(path);
    }
    match path.strip_prefix(dir)? {
        "" => Some(""),
        rest => rest.strip_prefix('/'),
    }
}

/// `path` as a person standing in `dir` names it (both repository paths): `../` for each directory of `dir` that does
/// not hold it.
pub fn seen_from(dir: &str, path: &str) -> String {
    let mut up = String::new();
    for above in ancestors(dir) {
        if let Some(rest) = within(above, path) {
            return format!("{up}{rest}");
        }
        up.push_str("../");
    }
    format!("{up}{path}")
}

/// Whether the repository path `path` is the directory `dir` or below it; `""` (the root) holds every path.
pub fn under(dir: &str, path: &str) -> bool {
    within(dir, path).is_some()
}

/// Whether the repository path `path` is below a dot directory of the root (`.claude/`, `.forge/`).
pub fn in_dot_dir(path: &str) -> bool {
    path.starts_with('.') && path.contains('/')
}

/// The deepest of `dirs` (repository directories) at or above `path`: the unit holding it, when `dirs` are units'.
pub fn deepest<'a, D: AsRef<str> + ?Sized + 'a>(dirs: impl IntoIterator<Item = &'a D>, path: &str) -> Option<&'a D> {
    dirs.into_iter().filter(|d| under(d.as_ref(), path)).max_by_key(|d| d.as_ref().len())
}

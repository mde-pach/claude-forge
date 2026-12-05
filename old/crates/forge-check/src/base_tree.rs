//! The project as it was at the base (`forge_base_tree`), in a temporary directory, for running
//! a typecheck or the failing tests there (§10.1 step 4, §10.6).
//!
//! The files git sees now (tracked and untracked, not ignored) are copied, with the change
//! undone from the base copies (files added by the change left out). Of the ignored paths:
//! caches test runs rewrite (the role `tool-caches`) are left out; the ecosystems' environments
//! (§5.3: a directory holding an environment's marker, or named as one) are taken as their
//! `base` says: linked whole, then readied by their ecosystem's `prepare` code (Python's
//! virtual environments: the project's own code they import, editable installs, taken from the
//! copy through `PYTHONPATH`), or rebuilt from links to their packages (each `node_modules`), a
//! link to a package of the repository pointing to that package in the copy; everything else
//! (`.env`, a SQLite file, `dist/`) is copied.
//! The repository, its index and its working tree are never written.

use std::path::{Path, PathBuf};

use forge_packs::ecosystem::BaseAs;

use crate::change::{ChangeSet, Git, split_z};

/// Ignored files over this size in all are not copied: the comparison is not possible.
pub const COPY_LIMIT_BYTES: u64 = 256 * 1024 * 1024;

/// The file role of the caches test and lint runs rewrite, left out of the copy.
pub const TOOL_CACHES: &str = "tool-caches";

/// A base tree.
pub struct BaseTree {
    pub dir: tempfile::TempDir,
    /// The variables a run there sets (the environments' `prepare`: `PYTHONPATH`).
    pub env: Vec<(String, std::ffi::OsString)>,
}

impl BaseTree {
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
}

fn dir_size(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if m.is_file() {
        return m.len();
    }
    if !m.is_dir() {
        return 0;
    }
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

fn copy_rec(src: &Path, dst: &Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(src)?;
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d)?;
    }
    if m.file_type().is_symlink() {
        let to = std::fs::read_link(src)?;
        std::os::unix::fs::symlink(to, dst)
    } else if m.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)?.flatten() {
            copy_rec(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ())
    }
}

fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    if let Some(d) = at.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::os::unix::fs::symlink(to, at)
}

/// The files git sees in `root` (tracked, and untracked but not ignored) that `keep` accepts,
/// as they are in the base, copied into `dest`: a changed file from its base copy (`inbase`,
/// `base_copy`), a file the change added left out. The first step of [`build`], and the whole
/// copy for a tool that reads only source files (`forge_condor`).
pub fn copy_sources(
    root: &Path,
    dest: &Path,
    is_changed: &dyn Fn(&str) -> bool,
    inbase: &[String],
    base_copy: &dyn Fn(&str) -> Option<PathBuf>,
    keep: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let files = Git::new(root)
        .run(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .map_err(|_| "the files of the tree could not be listed".to_string())?;
    for f in split_z(&files) {
        if is_changed(&f) || !keep(&f) {
            continue;
        }
        let src = root.join(&f);
        if src.symlink_metadata().is_ok() {
            copy_rec(&src, &dest.join(&f)).map_err(|e| format!("{f} could not be copied ({e})"))?;
        }
    }
    for f in inbase.iter().filter(|f| keep(f)) {
        if let Some(b) = base_copy(f) {
            copy_rec(&b, &dest.join(f)).map_err(|e| format!("{f} could not be copied ({e})"))?;
        }
    }
    Ok(())
}

/// Builds the base tree; `Err` says why the copy cannot be made or isolated (for the person).
pub fn build(change: &ChangeSet, caches: &[String]) -> Result<BaseTree, String> {
    build_at(
        &change.root,
        &|f| change.is_changed(f),
        &change.inbase,
        &|f| change.base_copy(f),
        caches,
    )
}

/// [`build`] from the pieces of a change a builtin has (its root, which files changed, those
/// in the base and their base copies, the caches' patterns): for a whole-project tool a builtin runs a second time
/// at the base (a reader's `base: {tree: true}`, §16.5: knip, dependency-cruiser).
pub fn build_at(
    root: &Path,
    is_changed: &dyn Fn(&str) -> bool,
    inbase: &[String],
    base_copy: &dyn Fn(&str) -> Option<PathBuf>,
    caches: &[String],
) -> Result<BaseTree, String> {
    let caches = forge_packs::glob::Globs::new(caches);
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let git = Git::new(&root);
    let dir = tempfile::Builder::new()
        .prefix("forge-base-tree.")
        .tempdir()
        .map_err(|e| format!("the copy of the tree could not be made ({e})"))?;
    let dest = dir.path().to_path_buf();
    copy_sources(&root, &dest, is_changed, inbase, base_copy, &|_| true)?;
    let ignored = git
        .run(&[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ])
        .unwrap_or_default();
    // environments linked whole, by ecosystem, for their `prepare`
    let mut linked: Vec<(&str, Vec<String>)> = Vec::new();
    let mut copy = Vec::new();
    for f in split_z(&ignored) {
        let f = f.trim_end_matches('/').to_string();
        if f.is_empty() || dest.join(&f).symlink_metadata().is_ok() {
            continue;
        }
        let name = f.rsplit('/').next().unwrap_or(&f);
        if caches.matches(&f) {
            continue;
        }
        let src = root.join(&f);
        match crate::environment::environment_at(&src, name) {
            Some((eco, e)) if e.base.how == BaseAs::Link => {
                link(&src, &dest.join(&f)).map_err(|e| e.to_string())?;
                match linked.iter_mut().find(|(x, _)| *x == eco) {
                    Some((_, dirs)) => dirs.push(f),
                    None => linked.push((eco, vec![f])),
                }
            }
            Some((eco, e)) => {
                let scoped = forge_ecosystems::names(crate::environment::data().names(eco)).scoped;
                modules(&root, &f, &dest, &caches, scoped, &e.dir)
                    .map_err(|e| format!("{f} could not be linked ({e})"))?;
            }
            None => copy.push(f),
        }
    }
    let size: u64 = copy.iter().map(|f| dir_size(&root.join(f))).sum();
    if size > COPY_LIMIT_BYTES {
        return Err(format!(
            "the files git ignores here ({} KiB, e.g. {}) are too large to copy",
            size / 1024,
            copy[0]
        ));
    }
    for f in &copy {
        let _ = copy_rec(&root.join(f), &dest.join(f));
    }
    let mut env = Vec::new();
    for (eco, dirs) in &linked {
        let prepare = crate::environment::data()
            .environment(eco)
            .and_then(|e| e.base.prepare.as_deref())
            .and_then(forge_ecosystems::prepare);
        if let Some(prepare) = prepare {
            env.extend(prepare(&root, dirs, &dest)?);
        }
    }
    Ok(BaseTree { dir, env })
}

/// `forge_base_modules`: `dest/<nm>` as a directory of links to the packages of `<nm>` (an
/// environment taken as `packages`), its caches left out; `scoped`: a directory of a scope
/// (`@scope`) holds packages.
fn modules(
    root: &Path,
    nm: &str,
    dest: &Path,
    caches: &forge_packs::glob::Globs,
    scoped: bool,
    env_dir: &str,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dest.join(nm))?;
    for e in std::fs::read_dir(root.join(nm))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let rel = format!("{nm}/{name}");
        if caches.matches(&rel) {
            continue;
        }
        let ft = e.file_type()?;
        if scoped && ft.is_dir() && name.starts_with('@') {
            std::fs::create_dir_all(dest.join(&rel))?;
            for s in std::fs::read_dir(e.path())?.flatten() {
                let srel = format!("{rel}/{}", s.file_name().to_string_lossy());
                link_package(root, &srel, dest, env_dir)?;
            }
            continue;
        }
        link_package(root, &rel, dest, env_dir)?;
    }
    Ok(())
}

/// `forge_base_link`: a link to the package, or, for a link to a directory of the repository
/// outside an environment of its kind (a workspace package), to that directory in the copy.
fn link_package(root: &Path, rel: &str, dest: &Path, env_dir: &str) -> std::io::Result<()> {
    let src = root.join(rel);
    let mut to = src.clone();
    if src.symlink_metadata()?.file_type().is_symlink()
        && let Ok(real) = std::fs::canonicalize(&src)
        && real.is_dir()
        && let Ok(inside) = real.strip_prefix(root)
        && !format!("/{}/", inside.display()).contains(&format!("/{env_dir}/"))
    {
        to = dest.join(inside);
    }
    link(&to, &dest.join(rel))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn environments_are_taken_as_the_ecosystem_data_says() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let w = |f: &str, t: &str| {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(".gitignore", "node_modules/\nenv/\n.vite/\ndist/\n");
        w("packages/app/package.json", "{}");
        w("node_modules/left-pad/index.js", "x");
        w("node_modules/@a/b/index.js", "x");
        w("node_modules/.vite/deps.json", "{}");
        w("node_modules/.cache/x", "x");
        w("node_modules/.vitest/r.json", "{}");
        w("env/pyvenv.cfg", "home = /usr/bin\n");
        w(".vite/x", "x");
        w("dist/out.js", "x");
        std::os::unix::fs::symlink(root.join("packages/app"), root.join("node_modules/app"))
            .unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(&root)
                    .output()
                    .unwrap()
                    .status
                    .success()
            )
        };
        git(&["init", "-q"]);
        let roles = crate::scope::Roles::defaults();
        let t = build_at(
            &root,
            &|_| false,
            &[],
            &|_| None,
            roles.patterns(TOOL_CACHES),
        )
        .unwrap();
        let dest = t.path();
        let is_link = |f: &str| {
            dest.join(f)
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
        };
        // a virtualenv (its marker): linked whole; no path to add
        assert!(is_link("env"));
        assert!(t.env.is_empty());
        // node_modules: a directory of links, a scope one level deeper, the caches left out, a
        // workspace package pointing into the copy
        assert!(!is_link("node_modules") && dest.join("node_modules").is_dir());
        assert!(is_link("node_modules/left-pad") && is_link("node_modules/@a/b"));
        for cache in [".vite", ".cache", ".vitest"] {
            assert!(!dest.join("node_modules").join(cache).exists(), "{cache}");
        }
        assert_eq!(
            std::fs::read_link(dest.join("node_modules/app")).unwrap(),
            dest.join("packages/app")
        );
        // other ignored paths: caches left out, the rest copied
        assert!(!dest.join(".vite").exists());
        assert!(dest.join("dist/out.js").is_file() && !is_link("dist"));
    }
}

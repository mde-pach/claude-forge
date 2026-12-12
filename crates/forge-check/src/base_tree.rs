//! A copy of the base tree (08.44), where an action runs again to tell what the change caused from what was already
//! there (08.43). It holds the files git sees with the change undone: every tracked and untracked file not ignored
//! as it is, each changed file as its base copy, a file the change added left out. Of the files git ignores, the
//! files of roles marked `tool_cache` are left out; each unit's environment inside the repository (03.66) is linked
//! whole and readied by its ecosystem's
//! `prepare` code (`base: {as: link}`), or rebuilt from links to its packages (`base: {as: packages}`); the rest is
//! copied. The repository, its index and its working tree are never written.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use forge_core::world::World;
use forge_core::world::git::{GitRepo, Listed};
use forge_packs::Catalog;
use forge_packs::model::code::kind;
use forge_packs::model::environment::{BaseAs, Environment};
use forge_sdk::Registry;
use forge_sdk::ecosystem::PrepareInput;

use crate::change::Change;

/// The most bytes of ignored files a copy takes: past it the comparison is not made (08.44's `why`).
const COPY_LIMIT_BYTES: u64 = 256 * 1024 * 1024;

/// A base tree copy, with the variables a run in it sets (its environments' `prepare`).
#[derive(Debug)]
pub(crate) struct BaseTree {
    pub(crate) dir: PathBuf,
    pub(crate) env: Vec<(String, OsString)>,
}

/// One ecosystem's environment, with its `prepare` code.
struct EnvKind<'c> {
    id: &'c str,
    env: &'c Environment,
    prepare: Option<&'c forge_packs::model::code::CodeRef<kind::Prepare>>,
}

/// What building a copy reads.
pub(crate) struct Ground<'a> {
    pub(crate) git: &'a GitRepo,
    pub(crate) catalog: &'a Catalog,
    pub(crate) registry: &'a Registry,
    pub(crate) world: &'a World,
    /// The ports' tools a `prepare` sees (none of its own: it runs the environment's interpreter).
    pub(crate) tools: &'a dyn forge_sdk::tools::Tools,
    /// Whether a path is a file of a role marked `tool_cache`.
    pub(crate) tool_cache: &'a dyn Fn(&str) -> bool,
    /// The units' environments (03.66): those inside the repository are linked or rebuilt.
    pub(crate) environments: &'a [forge_tools::unit::EnvironmentRecord],
}

fn environments(catalog: &Catalog) -> Vec<EnvKind<'_>> {
    catalog
        .ecosystems()
        .ecosystems
        .values()
        .filter_map(|e| Some(EnvKind { id: e.id.as_str(), env: e.environment.as_ref()?, prepare: e.prepare.as_ref() }))
        .collect()
}

/// The environment a directory (repository-relative) is, if any: the root of a unit's environment.
fn environment_at<'e, 'c>(
    envs: &'e [EnvKind<'c>],
    found: &[forge_tools::unit::EnvironmentRecord],
    root: &Path,
    path: &str,
) -> Option<(usize, &'e EnvKind<'c>)> {
    let at = root.join(path);
    let record = found.iter().find(|r| r.inside && r.root.as_deref() == Some(at.as_path()))?;
    envs.iter().enumerate().find(|(_, k)| k.id == record.ecosystem)
}

fn copy_rec(src: &Path, dst: &Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(src)?;
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d)?;
    }
    if m.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(src)?, dst)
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

fn size(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if m.is_file() {
        return m.len();
    }
    if !m.is_dir() {
        return 0;
    }
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| size(&e.path())).sum()).unwrap_or(0)
}

/// `dest/<rel>` as a directory of links to the entries of `root/<rel>` (an environment taken as `packages`): a link
/// to a directory of the repository outside the environment (a workspace package) points into the copy; a real
/// directory holding such links (a scope) is rebuilt the same way.
fn packages(root: &Path, rel: &str, dest: &Path, tool_cache: &dyn Fn(&str) -> bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dest.join(rel))?;
    let env_root = root.join(rel);
    for e in std::fs::read_dir(&env_root)?.flatten() {
        let entry = format!("{rel}/{}", e.file_name().to_string_lossy());
        if tool_cache(&entry) {
            continue;
        }
        let src = root.join(&entry);
        let ft = e.file_type()?;
        if ft.is_symlink() {
            let mut to = src.clone();
            if let Ok(real) = std::fs::canonicalize(&src)
                && let Ok(inside) = real.strip_prefix(root)
                && !real.starts_with(&env_root)
            {
                to = dest.join(inside);
            }
            link(&to, &dest.join(&entry))?;
        } else if ft.is_dir() && holds_links(&src) {
            packages(root, &entry, dest, tool_cache)?;
        } else {
            link(&src, &dest.join(&entry))?;
        }
    }
    Ok(())
}

fn holds_links(dir: &Path) -> bool {
    std::fs::read_dir(dir).map(|rd| rd.flatten().any(|e| e.file_type().is_ok_and(|t| t.is_symlink()))).unwrap_or(false)
}

impl Ground<'_> {
    /// Builds the copy at `dest`; `Err` says why it cannot be made (for 08.44's note).
    pub(crate) fn build(&self, change: &Change, dest: &Path) -> Result<BaseTree, String> {
        let _ = std::fs::remove_dir_all(dest);
        std::fs::create_dir_all(dest).map_err(|e| format!("the copy could not be made ({e})"))?;
        self.copy_seen(change, dest)?;
        let envs = environments(self.catalog);
        let linked = self.place_ignored(&envs, dest)?;
        let mut env = Vec::new();
        let ports = forge_sdk::Ports::of(self.world, self.tools);
        for (i, dirs) in &linked {
            let Some(code) = envs[*i].prepare else {
                continue;
            };
            let prepare = self.registry.get::<kind::Prepare>(code).map_err(|e| e.to_string())?;
            let input = PrepareInput { root: self.git.root(), copy: dest, environments: dirs };
            let vars = prepare(&input, &ports).map_err(|e| e.0)?;
            env.extend(vars.into_iter().map(|v| (v.name, v.value)));
        }
        Ok(BaseTree { dir: dest.to_path_buf(), env })
    }

    /// The files git sees, with the change undone: each unchanged one as it is, each changed one as its base copy.
    fn copy_seen(&self, change: &Change, dest: &Path) -> Result<(), String> {
        let root = self.git.root();
        let seen = self
            .git
            .ls_files(Listed::TrackedAndUntracked, &[])
            .map_err(|e| format!("the files of the tree could not be listed ({e})"))?;
        let changed = |p: &str| change.changed.iter().any(|c| c == p);
        let unchanged = seen.iter().filter(|f| !changed(f) && !(self.tool_cache)(f)).map(|f| (root.join(f), f));
        let base = change.in_base.iter().filter_map(|f| Some((change.base_copy(f)?, f)));
        for (src, f) in unchanged.filter(|(src, _)| src.symlink_metadata().is_ok()).chain(base) {
            copy_rec(&src, &dest.join(f)).map_err(|e| format!("{f} could not be copied ({e})"))?;
        }
        Ok(())
    }

    /// The files git ignores: an environment linked whole (grouped by environment, for its `prepare`) or rebuilt
    /// from links to its packages, the rest copied unless they are too large.
    fn place_ignored(&self, envs: &[EnvKind<'_>], dest: &Path) -> Result<Vec<(usize, Vec<String>)>, String> {
        let root = self.git.root();
        let ignored = self
            .git
            .run(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])
            .map_err(|e| format!("the ignored files could not be listed ({e})"))?;
        let mut linked: Vec<(usize, Vec<String>)> = Vec::new();
        let mut copied = Vec::new();
        let paths = ignored.split(|b| *b == 0).map(|f| String::from_utf8_lossy(f).trim_end_matches('/').to_owned());
        for f in paths.filter(|f| !f.is_empty() && !(self.tool_cache)(f) && dest.join(f).symlink_metadata().is_err()) {
            let not_linked = |e: std::io::Error| format!("{f} could not be linked ({e})");
            match environment_at(envs, self.environments, root, &f) {
                Some((i, k)) if k.env.base.as_ == BaseAs::Link => {
                    link(&root.join(&f), &dest.join(&f)).map_err(not_linked)?;
                    match linked.iter_mut().find(|(x, _)| *x == i) {
                        Some((_, dirs)) => dirs.push(f),
                        None => linked.push((i, vec![f])),
                    }
                }
                Some(_) => packages(root, &f, dest, self.tool_cache).map_err(not_linked)?,
                None => copied.push(f),
            }
        }
        let total: u64 = copied.iter().map(|f| size(&root.join(f))).sum();
        if total > COPY_LIMIT_BYTES {
            let first = copied.first().map_or("", String::as_str);
            return Err(format!(
                "the files git ignores here ({} KiB, {first} among them) are too large to copy",
                total / 1024
            ));
        }
        for f in &copied {
            // An ignored file that cannot be copied is one the base tree goes without.
            let _ = copy_rec(&root.join(f), &dest.join(f));
        }
        Ok(linked)
    }
}

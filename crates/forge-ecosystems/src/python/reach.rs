//! Whether a Python file can see a package's types (06.164): it imports the package, a project module that does
//! (followed transitively), or a module of an installed distribution that is or requires one providing it
//! (followed through `Requires-Dist`). Unsure is yes: a package no installed distribution provides (the standard
//! library's), a file Forge cannot read, an environment it cannot find.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use forge_sdk::files::{FileView, python_module};
use forge_sdk::version::pep503;

use super::imports::import_spans;
use super::installed::{dists, package_dirs};

/// A file's size and modification time: what tells a kept reading is still the file's.
type Stamp = (u64, Option<SystemTime>);

fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

fn stamps(dirs: &[PathBuf]) -> Vec<Option<Stamp>> {
    dirs.iter().map(|d| stamp(d)).collect()
}

/// What answering needs: where the project's modules and the installed distributions are, and what was read.
#[derive(Debug, Default)]
pub(super) struct Reach {
    /// Where the project's absolute imports resolve, in order.
    roots: Vec<PathBuf>,
    /// The environment's package directories; none when it was not found.
    sites: Vec<PathBuf>,
    /// The installed distributions, read as the package directories were at their stamps.
    dists: Option<(Vec<Option<Stamp>>, Dists)>,
    /// Each file's imports, read as it was at its stamp.
    imports: HashMap<PathBuf, (Stamp, Vec<String>)>,
    /// The answers of the question being answered, by (file, packages): files do not change during one.
    answers: HashMap<(PathBuf, Vec<String>), bool>,
}

#[derive(Debug, Default)]
struct Dists {
    /// Each distribution's requirements (every one, extras included), by PEP 503 name.
    requires: HashMap<String, BTreeSet<String>>,
    /// The distributions providing each top-level module.
    owners: HashMap<String, Vec<String>>,
}

impl Reach {
    /// The reach of a service whose interpreter is `python` (its environment's), whose project's modules resolve
    /// from `roots`.
    pub(super) fn new(python: Option<&Path>, roots: Vec<PathBuf>) -> Reach {
        let env = python.and_then(|p| p.parent()?.parent());
        Reach { roots, sites: env.map(package_dirs).unwrap_or_default(), ..Reach::default() }
    }

    /// Whether the service's environment was found.
    pub(super) fn has_environment(&self) -> bool {
        !self.sites.is_empty()
    }

    /// A question begins: files and the environment may have changed since the last.
    pub(super) fn asking(&mut self) {
        self.answers.clear();
        let now = stamps(&self.sites);
        self.dists.take_if(|(read, _)| *read != now);
    }

    /// Whether `file` can see a type of one of `packages` (top-level module names).
    pub(super) fn reaches(&mut self, file: &Path, packages: &[String]) -> bool {
        if !self.has_environment() {
            return true;
        }
        let (_, dists) = self.dists.get_or_insert_with(|| (stamps(&self.sites), Dists::of(&self.sites)));
        // a package no installed distribution provides could come from anywhere
        let Some(wanted) = packages.iter().map(|p| dists.owners.get(p)).collect::<Option<Vec<_>>>() else {
            return true;
        };
        let wanted: BTreeSet<String> = wanted.into_iter().flatten().cloned().collect();
        let mut seen = BTreeSet::new();
        let answer = self.walk(file, packages, &wanted, &mut seen);
        // a walk that found nothing went everywhere each file it saw leads: none of them reaches
        let found = if answer { BTreeSet::from([file.to_path_buf()]) } else { seen };
        for f in found {
            self.answers.insert((f, packages.to_vec()), answer);
        }
        answer
    }

    fn walk(
        &mut self,
        file: &Path,
        packages: &[String],
        wanted: &BTreeSet<String>,
        seen: &mut BTreeSet<PathBuf>,
    ) -> bool {
        if let Some(&a) = self.answers.get(&(file.to_path_buf(), packages.to_vec())) {
            return a;
        }
        if !seen.insert(file.to_path_buf()) {
            return false;
        }
        let Some(modules) = self.imports_of(file) else { return true };
        for module in modules {
            let top = module.trim_start_matches('.').split('.').next().unwrap_or_default();
            if !module.starts_with('.') && packages.iter().any(|p| p == top) {
                return true;
            }
            if let Some(files) = self.project_files(&module, file) {
                if files.iter().any(|f| self.walk(f, packages, wanted, seen)) {
                    return true;
                }
            } else if let Some((_, dists)) = &self.dists
                && dists.owners.get(top).is_some_and(|ds| ds.iter().any(|d| dists.requires_any(d, wanted)))
            {
                return true;
            }
            // else the interpreter's own module, or one not installed (its types are unknown): no
        }
        false
    }

    /// The modules `file` imports, read again only when it changed.
    fn imports_of(&mut self, file: &Path) -> Option<Vec<String>> {
        let now = stamp(file)?;
        if let Some((s, m)) = self.imports.get(file)
            && *s == now
        {
            return Some(m.clone());
        }
        let modules = imported(&std::fs::read_to_string(file).ok()?);
        self.imports.insert(file.to_path_buf(), (now, modules.clone()));
        Some(modules)
    }

    /// The project files importing `module` runs (its packages' `__init__.py` and the module), when it is the
    /// project's; a relative module (`.x`) from the package of `from`.
    fn project_files(&self, module: &str, from: &Path) -> Option<Vec<PathBuf>> {
        let dots = module.len() - module.trim_start_matches('.').len();
        let segs: Vec<&str> = module[dots..].split('.').filter(|s| !s.is_empty()).collect();
        let bases = if dots > 0 {
            let mut dir = from.parent()?;
            for _ in 1..dots {
                dir = dir.parent()?;
            }
            vec![dir.to_path_buf()]
        } else {
            self.roots.clone()
        };
        bases.into_iter().find_map(|base| resolve(&base, &segs, dots > 0))
    }
}

/// The files importing the module `segs` from `base` runs, when it is there; `relative`: `base` is a package.
fn resolve(base: &Path, segs: &[&str], relative: bool) -> Option<Vec<PathBuf>> {
    let mut files = if relative { vec![base.join("__init__.py")] } else { Vec::new() };
    let mut found = relative;
    for end in 1..=segs.len() {
        let [module, package] = python_module(&segs[..end].join(".")).map(|f| base.join(f));
        let last = end == segs.len();
        if package.parent().is_some_and(Path::is_dir) {
            files.push(package);
        } else if last && module.is_file() {
            files.push(module);
        } else if !(last && found) {
            return None;
        }
        // else `from pkg import name`: a name of the package, not a module of it
        found = true;
    }
    found.then(|| files.into_iter().filter(|f| f.is_file()).collect())
}

impl Dists {
    /// The distributions installed in the package directories `sites`.
    fn of(sites: &[PathBuf]) -> Dists {
        let mut d = Dists::default();
        for dist in sites.iter().flat_map(|site| dists(&FileView::new(site))) {
            let name = pep503(&dist.name);
            for top in dist.modules() {
                d.owners.entry(top).or_default().push(name.clone());
            }
            d.requires.insert(name, dist.requires());
        }
        d
    }

    /// Whether `dist` is one of `wanted` or requires one, transitively.
    fn requires_any(&self, dist: &str, wanted: &BTreeSet<String>) -> bool {
        let mut todo = vec![dist.to_owned()];
        let mut seen = BTreeSet::new();
        while let Some(d) = todo.pop() {
            if wanted.contains(&d) {
                return true;
            }
            if seen.insert(d.clone()) {
                todo.extend(self.requires.get(&d).into_iter().flatten().cloned());
            }
        }
        false
    }
}

/// The modules `text` imports (`from x import y`: `x` and `x.y`; relative ones keep their dots).
fn imported(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (a, b) in import_spans(text) {
        let stmt = text[a..b].replace(['(', ')', '\\', '\n'], " ");
        let stmt = stmt.split('#').next().unwrap_or_default();
        let words: Vec<&str> = stmt.split_whitespace().collect();
        match words.as_slice() {
            ["import", rest @ ..] => {
                out.extend(rest.join(" ").split(',').filter_map(|p| p.split_whitespace().next()).map(str::to_owned));
            }
            ["from", base, "import", rest @ ..] => {
                out.push((*base).to_owned());
                let sep = if base.ends_with('.') { "" } else { "." };
                for name in rest.join(" ").split(',').filter_map(|p| p.split_whitespace().next()) {
                    if name != "*" {
                        out.push(format!("{base}{sep}{name}"));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

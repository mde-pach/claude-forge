//! Whether a Python file can see a package's types (06.164): it imports the package, a project module that does
//! (followed transitively), or a module of an installed distribution that is or requires one providing it
//! (followed through `Requires-Dist`). Unsure is yes: a package no installed distribution provides (the standard
//! library's), a file Forge cannot read, an environment it cannot find.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::imports::import_spans;

/// A file's size and modification time: what tells a kept reading is still the file's.
type Stamp = (u64, Option<SystemTime>);

fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

/// What answering needs: where the project's modules and the installed distributions are, and what was read.
#[derive(Debug, Default)]
pub(super) struct Reach {
    /// Where the project's absolute imports resolve, in order.
    roots: Vec<PathBuf>,
    /// The environment's site-packages, when found.
    site: Option<PathBuf>,
    /// The installed distributions, read as site-packages was at its stamp.
    dists: Option<(Option<Stamp>, Dists)>,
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
        Reach { roots, site: python.and_then(site_packages), ..Reach::default() }
    }

    /// Whether the service's environment was found.
    pub(super) fn has_environment(&self) -> bool {
        self.site.is_some()
    }

    /// A question begins: files and the environment may have changed since the last.
    pub(super) fn asking(&mut self) {
        self.answers.clear();
        if let Some(site) = &self.site
            && self.dists.as_ref().is_some_and(|(s, _)| *s != stamp(site))
        {
            self.dists = None;
        }
    }

    /// Whether `file` can see a type of one of `packages` (top-level module names).
    pub(super) fn reaches(&mut self, file: &Path, packages: &[String]) -> bool {
        let Some(site) = &self.site else { return true };
        let (_, dists) = self.dists.get_or_insert_with(|| (stamp(site), Dists::of(site)));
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
    let existing = |files: Vec<PathBuf>| files.into_iter().filter(|f| f.is_file()).collect();
    let mut files = if relative { vec![base.join("__init__.py")] } else { Vec::new() };
    let mut dir = base.to_path_buf();
    for (i, seg) in segs.iter().enumerate() {
        let last = i + 1 == segs.len();
        let package = dir.join(seg);
        if package.is_dir() {
            files.push(package.join("__init__.py"));
            dir = package;
        } else if last && dir.join(format!("{seg}.py")).is_file() {
            files.push(dir.join(format!("{seg}.py")));
        } else {
            // `from pkg import name`: a name of the package, not a module of it
            return ((i > 0 || relative) && last).then(|| existing(files));
        }
    }
    (relative || !segs.is_empty()).then(|| existing(files))
}

impl Dists {
    /// The distributions installed in `site`.
    fn of(site: &Path) -> Dists {
        let mut d = Dists::default();
        for e in std::fs::read_dir(site).into_iter().flatten().flatten() {
            let dir = e.path();
            let Some(stem) = dir.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".dist-info")) else {
                continue;
            };
            let name = normalized(stem.split('-').next().unwrap_or(stem));
            let metadata = std::fs::read_to_string(dir.join("METADATA")).unwrap_or_default();
            let requires = metadata
                .lines()
                .filter_map(|l| l.strip_prefix("Requires-Dist:"))
                .map(|r| {
                    normalized(
                        r.trim().split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c))).next().unwrap_or(""),
                    )
                })
                .filter(|r| !r.is_empty())
                .collect();
            for top in tops_of(&dir) {
                d.owners.entry(top).or_default().push(name.clone());
            }
            d.requires.insert(name, requires);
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

/// The top-level modules a `.dist-info` directory's distribution installs: its `top_level.txt`, else its `RECORD`.
fn tops_of(dir: &Path) -> BTreeSet<String> {
    let listed: BTreeSet<String> = std::fs::read_to_string(dir.join("top_level.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    std::fs::read_to_string(dir.join("RECORD"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split(',').next())
        .filter_map(|p| {
            let (first, nested) = p.split_once('/').map_or((p, false), |(f, _)| (f, true));
            let top = if nested { first } else { first.strip_suffix(".py")? };
            let skip = top.contains('.') || top.contains('-') || top == "__pycache__" || top.is_empty();
            (!skip).then(|| top.to_owned())
        })
        .collect()
}

/// The site-packages of the environment whose interpreter is `python` (`<env>/bin/python`).
fn site_packages(python: &Path) -> Option<PathBuf> {
    let env = python.parent()?.parent()?;
    let found =
        std::fs::read_dir(env.join("lib")).into_iter().flatten().flatten().map(|e| e.path().join("site-packages"));
    found.chain([env.join("Lib/site-packages")]).find(|p| p.is_dir())
}

/// A distribution name as PEP 503 compares it.
fn normalized(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if "-_.".contains(c) {
            dash = true;
        } else {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.extend(c.to_lowercase());
        }
    }
    out
}

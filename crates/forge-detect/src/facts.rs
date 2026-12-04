//! What detection sees (`readProjectFacts` in `src/packs.ts`): the root and each workspace
//! package, each with its own dependencies (never merged: next@14 in one package and next@16
//! in another are two facts), files and package managers. A pack is detected when it is
//! detected in one of them.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use forge_ecosystems::Names;
use forge_packs::ecosystem::{Data, Library, Test};
use forge_packs::glob::{glob_match, glob_to_regex};
use forge_packs::model::{DepSpec, Ecosystem};
use regex::Regex;
use serde_json::Value;

use crate::deps::{self, Deps};
use crate::locks;
use crate::signals::DirCtx;
use crate::versions::satisfies;

/// Files detection reads the contents of (content_any, yaml_keys) are at most this large.
const DETECT_READ_MAX: u64 = 1024 * 1024;

/// The facts of the root or of one workspace package.
#[derive(Debug)]
pub struct DepFacts {
    /// The package's directory, relative to the repository ("" for the root).
    pub dir: String,
    /// By ecosystem id (§5.3): name → resolved or lowest declared version ("" when unknown).
    pub deps: BTreeMap<Ecosystem, Deps>,
    /// How each ecosystem's names compare (the ecosystem data's `names`).
    names: BTreeMap<String, Names>,
    /// Ecosystems the project publishes a library to.
    pub library: BTreeSet<Ecosystem>,
    /// Named facts for `when:` conditions, as the ecosystem data declares them (`python.pm`,
    /// `js.pm` …).
    pub facts: BTreeMap<String, String>,
    /// Its own files, relative to `dir` (the root's: those outside every workspace package).
    pub files: Vec<String>,
    abs: PathBuf,
    memo: RefCell<HashMap<String, bool>>,
}

/// The root and the workspace packages.
#[derive(Debug)]
pub struct ProjectFacts {
    pub root: DepFacts,
    pub workspaces: Vec<DepFacts>,
}

impl DepFacts {
    /// The dependencies declared here in one ecosystem.
    pub fn deps(&self, eco: &str) -> &Deps {
        static NONE: Deps = Deps::new();
        self.deps
            .iter()
            .find(|(e, _)| e.as_str() == eco)
            .map_or(&NONE, |(_, d)| d)
    }

    fn memo(&self, key: String, compute: impl FnOnce() -> bool) -> bool {
        if let Some(v) = self.memo.borrow().get(&key) {
            return *v;
        }
        let v = compute();
        self.memo.borrow_mut().insert(key, v);
        v
    }

    fn read(&self, rel: &str) -> String {
        let p = self.abs.join(rel);
        match std::fs::metadata(&p) {
            Ok(m) if m.len() <= DETECT_READ_MAX => std::fs::read_to_string(p).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// A file of its own matches the glob (and the glob reaches it, [`reaches`]).
    pub fn has_files(&self, glob: &str) -> bool {
        self.memo(format!("f\0{glob}"), || {
            let re = glob_to_regex(glob);
            self.files
                .iter()
                .any(|f| reaches(glob, f) && re.is_match(f).unwrap_or(false))
        })
    }

    /// A file matching one of the globs has a line matching the pattern (detect.content_any).
    pub fn contains(&self, globs: &[String], pattern: &str) -> bool {
        self.memo(format!("c\0{}\0{pattern}", globs.join("\0")), || {
            let res: Vec<_> = globs.iter().map(|g| (g, glob_to_regex(g))).collect();
            let Ok(line) = fancy_regex::Regex::new(&format!("(?m){pattern}")) else {
                return false;
            };
            self.files.iter().any(|f| {
                res.iter()
                    .any(|(g, re)| reaches(g, f) && re.is_match(f).unwrap_or(false))
                    && line.is_match(&self.read(f)).unwrap_or(false)
            })
        })
    }

    /// A file matching one of the globs outside vendored, generated and environment directories (detect.sources_any).
    pub fn sources(&self, globs: &[String]) -> bool {
        self.memo(format!("s\0{}", globs.join("\0")), || {
            let res: Vec<_> = globs.iter().map(|g| (g, glob_to_regex(g))).collect();
            self.files.iter().any(|f| {
                !is_vendored(f)
                    && res
                        .iter()
                        .any(|(g, re)| reaches(g, f) && re.is_match(f).unwrap_or(false))
            })
        })
    }

    /// A .yaml / .yml file's first document is a mapping with all these top-level keys (detect.yaml_keys).
    pub fn yaml_keys(&self, keys: &[String]) -> bool {
        self.memo(format!("y\0{}", keys.join("\0")), || {
            self.files
                .iter()
                .filter(|f| f.ends_with(".yaml") || f.ends_with(".yml"))
                .filter(|f| reaches("**/*.yaml", f))
                .any(|f| {
                    let top = first_document_keys(&self.read(f));
                    keys.iter().all(|k| top.contains(k))
                })
        })
    }

    /// Whether the dependency is declared here, in its range.
    pub fn dep_matches(&self, dep: &DepSpec) -> bool {
        let names = self
            .names
            .get(dep.ecosystem.as_str())
            .copied()
            .unwrap_or_default();
        let map = self.deps(dep.ecosystem.as_str());
        let name = names.normalise(&dep.name);
        // `@scope/*`: any package of a scope (`@testcontainers/postgresql`)
        if let Some(scope) = names.scope(&name) {
            return map
                .iter()
                .any(|(k, v)| k.starts_with(scope) && satisfies(v, dep.version.as_deref()));
        }
        map.get(&name)
            .is_some_and(|v| satisfies(v, dep.version.as_deref()))
    }

    /// The fact's value here (`python.pm` → `uv`).
    pub fn fact(&self, name: &str) -> Option<&str> {
        self.facts.get(name).map(String::as_str)
    }

    /// The package's directory on disk.
    pub fn path(&self) -> &Path {
        &self.abs
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectError {
    pub file: String,
    pub message: String,
}

impl std::fmt::Display for DetectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.message)
    }
}

impl std::error::Error for DetectError {}

/// Reads the facts of `repo`, whose files (tracked and untracked, not ignored) are `files`,
/// as its ecosystem data says (the built-in packs' and its local packs' `ecosystem.yaml`).
pub fn read_project_facts(repo: &Path, files: &[String]) -> Result<ProjectFacts, DetectError> {
    let data = forge_packs::ecosystem::of(repo).map_err(|e| DetectError {
        file: e.file.clone(),
        message: e.message.clone(),
    })?;
    let data: &Data = &data;
    let places = workspace_places(data, repo, files);
    PLACES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(repo.to_path_buf(), places.clone());
    let ws_dirs: Vec<String> = places.iter().map(|p| p.dir.clone()).collect();
    let mut own = files_by_package(files, &ws_dirs);
    let published = publish_signals(data, repo, files);
    // versions from the locks of each package's project root
    let mut locked: BTreeMap<String, BTreeMap<Ecosystem, Deps>> = BTreeMap::new();
    locked.insert(String::new(), locks::locked(repo, data));
    let root_own = own.remove("").unwrap_or_default();
    let mut root = read_dir_facts(data, repo, repo, "", root_own, true, &published)?;
    resolve(&mut root, &locked[""]);
    let mut workspaces = Vec::new();
    for p in places {
        let mine = own.remove(&p.dir).unwrap_or_default();
        let mut w = read_dir_facts(
            data,
            repo,
            &repo.join(&p.dir),
            &p.dir,
            mine,
            false,
            &published,
        )?;
        let lock = locked
            .entry(p.root.clone())
            .or_insert_with(|| locks::locked(&repo.join(&p.root), data));
        resolve(&mut w, lock);
        workspaces.push(w);
    }
    Ok(ProjectFacts { root, workspaces })
}

fn resolve(d: &mut DepFacts, locked: &BTreeMap<Ecosystem, Deps>) {
    for (eco, map) in d.deps.iter_mut() {
        let Some(lock) = locked.get(eco) else {
            continue;
        };
        for (name, v) in map.iter_mut() {
            if let Some(l) = lock.get(name) {
                *v = l.clone();
            }
        }
    }
}

/// The dependencies, libraries and facts of one directory (`readDeps`). The root's strict
/// manifests (package.json, pyproject.toml) must parse; a workspace package's may not.
fn read_dir_facts(
    data: &Data,
    repo: &Path,
    abs: &Path,
    dir: &str,
    own: Vec<String>,
    strict: bool,
    published: &BTreeSet<Ecosystem>,
) -> Result<DepFacts, DetectError> {
    let ctx = DirCtx::new(data, abs, repo, &own);
    if strict {
        ctx.check_strict().map_err(|e| DetectError {
            file: if dir.is_empty() {
                e.file
            } else {
                format!("{dir}/{}", e.file)
            },
            message: e.message,
        })?;
    }
    let deps = ctx.dependencies();
    let mut library = BTreeSet::new();
    for l in &data.libraries {
        let Some(format) = data
            .dependencies
            .iter()
            .find(|s| crate::deps::reads(s, &l.file))
            .map(|s| s.format)
        else {
            continue;
        };
        let doc = std::fs::read_to_string(abs.join(&l.file))
            .ok()
            .and_then(|t| deps::parse_format(format, &t).ok());
        if doc.is_some_and(|d| is_library_doc(l, &d, &own, published.contains(&l.ecosystem))) {
            library.insert(l.ecosystem.clone());
        }
    }
    let facts = ctx.facts();
    drop(ctx);
    Ok(DepFacts {
        dir: dir.to_string(),
        deps,
        names: data
            .ecosystems
            .iter()
            .map(|(id, e)| (id.clone(), forge_ecosystems::names(e.names.as_deref())))
            .collect(),
        library,
        facts,
        files: own,
        abs: abs.to_path_buf(),
        memo: RefCell::new(HashMap::new()),
    })
}

/// Whether a parsed manifest is a library of `eco` (`libraries:` in the built-in ecosystem
/// data): `own` are its package's files, `published` whether the project publishes to `eco`.
pub fn is_library(eco: &Ecosystem, doc: &Value, own: &[String], published: bool) -> bool {
    forge_packs::ecosystem::builtin()
        .libraries
        .iter()
        .filter(|l| l.ecosystem == *eco)
        .any(|l| is_library_doc(l, doc, own, published))
}

fn is_library_doc(l: &Library, doc: &Value, own: &[String], published: bool) -> bool {
    l.all.iter().all(|t| test(t, doc, own, published))
}

fn test(t: &Test, doc: &Value, own: &[String], published: bool) -> bool {
    let mut ok = true;
    if let Some(k) = &t.key {
        let v = crate::roles::navigate(doc, k);
        ok &= match v {
            None => false,
            Some(v) => {
                let strings: Vec<&str> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                t.is.is_none_or(|kind| crate::signals::is_kind(&v, kind))
                    && t.equals.as_ref().is_none_or(|e| *e == v)
                    && (!t.nonempty || !strings.is_empty())
                    && t.item_matches.as_ref().is_none_or(|re| {
                        Regex::new(re).is_ok_and(|r| strings.iter().any(|s| r.is_match(s)))
                    })
            }
        };
    }
    if !t.files.is_empty() {
        ok &= own.iter().any(|f| t.files.iter().any(|g| glob_match(g, f)));
    }
    if t.published {
        ok &= published;
    }
    if let Some(n) = &t.not {
        ok &= !test(n, doc, own, published);
    }
    if !t.any.is_empty() {
        ok &= t.any.iter().any(|x| test(x, doc, own, published));
    }
    ok && t.all.iter().all(|x| test(x, doc, own, published))
}

/// The ecosystems the project publishes to (`publish:` in the ecosystem data): release
/// set-ups found in CI files, or release tooling's files.
fn publish_signals(data: &Data, repo: &Path, files: &[String]) -> BTreeSet<Ecosystem> {
    let mut out = BTreeSet::new();
    for p in &data.publish {
        let named = |globs: &[String], f: &str| globs.iter().any(|g| glob_match(g, f));
        if files.iter().any(|f| named(&p.files, f)) {
            out.insert(p.ecosystem.clone());
            continue;
        }
        let Some(re) = p.matches.as_ref().and_then(|m| Regex::new(m).ok()) else {
            continue;
        };
        let mut text = String::new();
        for f in files.iter().filter(|f| named(&p.ci, f)) {
            text.push_str(&std::fs::read_to_string(repo.join(f)).unwrap_or_default());
            text.push('\n');
        }
        if re.is_match(&text) {
            out.insert(p.ecosystem.clone());
        }
    }
    out
}

/// The workspace packages of a monorepo, relative to the root (`workspaceDirs`), as the
/// built-in ecosystem data declares them.
pub fn workspace_dirs(repo: &Path, files: &[String]) -> Vec<String> {
    workspace_dirs_with(forge_packs::ecosystem::builtin(), repo, files)
}

pub fn workspace_dirs_with(data: &Data, repo: &Path, files: &[String]) -> Vec<String> {
    workspace_places(data, repo, files)
        .into_iter()
        .map(|p| p.dir)
        .collect()
}

/// A workspace package, and the root of the project it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Relative to the repository.
    pub dir: String,
    /// The project's root, relative to the repository ("": the repository's root): where its
    /// workspace is declared and its locks are, what a signal's `in: root` reads. A project
    /// of its own (below the root, in no declared workspace) is its own root.
    pub root: String,
}

/// The workspace packages (`workspaces:` in the ecosystem data): directories holding one of its
/// `packages` files (package.json, pyproject.toml), not under a `skip` directory, a hidden or
/// vendored one.
///
/// A project root's declarations (`members`: pnpm-workspace.yaml `packages`, package.json
/// `workspaces`, `[tool.uv.workspace]`, lerna.json), read relative to it, name its packages,
/// less its exclusions; a directory under a root that declares a workspace and does not name it
/// is not one. The repository's root is a project root; so is each directory holding a
/// `packages` file under a root that declares no workspace (a monorepo of projects side by side,
/// `server/` with its pyproject.toml and `clients/` with its pnpm workspace): it is a package,
/// and its own declarations name packages under it.
pub fn workspace_places(data: &Data, repo: &Path, files: &[String]) -> Vec<Place> {
    static SAFE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._@+/-]+$").expect("regex"));
    let mut manifests = BTreeSet::new();
    for f in files {
        let Some((dir, name)) = f.rsplit_once('/') else {
            continue;
        };
        if !data.workspaces.packages.iter().any(|p| p == name) {
            continue;
        }
        let skipped = dir.split('/').any(|seg| {
            data.workspaces.skip.iter().any(|s| s == seg)
                || seg.starts_with('.')
                || VENDORED.holds(seg)
        });
        if !skipped && SAFE.is_match(dir) {
            manifests.insert(dir.to_string());
        }
    }
    // shallow first, so a directory's project root is known before it is judged
    let mut ordered: Vec<&String> = manifests.iter().collect();
    ordered.sort_by_key(|d| (d.matches('/').count(), d.as_str()));
    let mut roots: BTreeMap<String, Option<Declared>> = BTreeMap::new();
    roots.insert(String::new(), declared(data, repo, ""));
    let mut out: Vec<Place> = Vec::new();
    for dir in ordered {
        // the nearest project root above it
        let root = dir
            .match_indices('/')
            .map(|(i, _)| &dir[..i])
            .rev()
            .chain(std::iter::once(""))
            .find(|a| roots.contains_key(*a))
            .unwrap_or("")
            .to_string();
        let under = |d: &str| {
            if root.is_empty() {
                d.to_string()
            } else {
                d.strip_prefix(&format!("{root}/")).unwrap_or(d).to_string()
            }
        };
        match &roots[&root] {
            Some(decl) => {
                if decl.names(&under(dir)) {
                    out.push(Place {
                        dir: dir.clone(),
                        root,
                    });
                }
            }
            None => {
                out.push(Place {
                    dir: dir.clone(),
                    root: dir.clone(),
                });
                roots.insert(dir.clone(), declared(data, repo, dir));
            }
        }
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

/// Each repository's workspace packages, as planning last read them.
static PLACES: LazyLock<std::sync::Mutex<HashMap<PathBuf, Vec<Place>>>> =
    LazyLock::new(Default::default);

/// The root of the project `dir` (a directory of `repo`) belongs to: its workspace package's
/// (`Place::root`), else the repository's. The places are computed once per repository.
pub fn project_root(data: &Data, repo: &Path, dir: &Path) -> PathBuf {
    let Ok(rel) = dir.strip_prefix(repo) else {
        return repo.to_path_buf();
    };
    let rel = rel.to_string_lossy().trim_end_matches('/').to_string();
    let mut cache = PLACES.lock().unwrap_or_else(|e| e.into_inner());
    let places = cache
        .entry(repo.to_path_buf())
        .or_insert_with(|| workspace_places(data, repo, &crate::list_repo_files(repo)));
    // the package holding it, the deepest first
    places
        .iter()
        .filter(|p| rel == p.dir || rel.starts_with(&format!("{}/", p.dir)))
        .max_by_key(|p| p.dir.len())
        .map_or_else(|| repo.to_path_buf(), |p| repo.join(&p.root))
}

/// A project root's workspace declaration: the globs of its packages, and the excluded ones.
struct Declared {
    include: Vec<String>,
    exclude: Vec<String>,
}

impl Declared {
    fn names(&self, dir: &str) -> bool {
        let excluded = self
            .exclude
            .iter()
            .any(|g| glob_match(g, dir) || glob_match(g, &format!("{dir}/")));
        self.include.iter().any(|g| glob_match(g, dir)) && !excluded
    }
}

/// The workspace `base` declares (relative to the repository), if it declares one.
fn declared(data: &Data, repo: &Path, base: &str) -> Option<Declared> {
    let mut include: Vec<String> = Vec::new();
    let mut exclude: Vec<String> = Vec::new();
    let mut any = false;
    let clean = |g: &str| g.trim_start_matches("./").trim_end_matches('/').to_string();
    let mut docs: HashMap<(String, u8), Option<Value>> = HashMap::new();
    for m in &data.workspaces.members {
        let (kind, key) = match (&m.yaml, &m.json, &m.toml) {
            (Some(k), _, _) => (0u8, k),
            (_, Some(k), _) => (1, k),
            (_, _, Some(k)) => (2, k),
            _ => continue,
        };
        let doc = docs
            .entry((m.file.clone(), kind))
            .or_insert_with(|| {
                let text = std::fs::read_to_string(repo.join(base).join(&m.file)).ok()?;
                match kind {
                    0 => forge_packs::yaml::parse_strict(&text).ok().map(|p| p.value),
                    1 => crate::jsonc::parse(&text).ok(),
                    _ => deps::parse_toml(&text).ok(),
                }
            })
            .clone();
        let Some(doc) = doc else { continue };
        let globs: Vec<String> = match crate::roles::navigate(&doc, key) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => m.default.clone(),
        };
        if globs.is_empty() {
            continue;
        }
        for g in globs {
            match g.strip_prefix('!') {
                Some(rest) => exclude.push(clean(rest)),
                None if m.exclude => exclude.push(clean(&g)),
                None => {
                    any = true;
                    include.push(clean(&g))
                }
            }
        }
    }
    any.then_some(Declared { include, exclude })
}

/// Each file under the workspace packages holding it (nested packages: each of them),
/// relative to the package, and under "" the files outside every package.
fn files_by_package(files: &[String], dirs: &[String]) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    out.insert(String::new(), Vec::new());
    for d in dirs {
        out.insert(d.clone(), Vec::new());
    }
    let set: BTreeSet<&str> = dirs.iter().map(String::as_str).collect();
    for f in files {
        let mut in_package = false;
        for (i, _) in f.match_indices('/') {
            if i == 0 {
                continue;
            }
            let d = &f[..i];
            if set.contains(d) {
                out.get_mut(d).expect("dir").push(f[i + 1..].to_string());
                in_package = true;
            }
        }
        if !in_package {
            out.get_mut("").expect("root").push(f.clone());
        }
    }
    out
}

/// Directories judged by name against a file role's patterns (`<name>/` matched, memoized):
/// the built-in packs' definitions, Forge's defaults.
struct DirRole {
    globs: forge_packs::glob::Globs,
    seen: std::sync::Mutex<std::collections::HashMap<String, bool>>,
}

impl DirRole {
    fn new(role: &str) -> DirRole {
        let defs = forge_packs::roles::builtin();
        DirRole {
            globs: forge_packs::glob::Globs::new(&forge_packs::roles::default_patterns(defs, role)),
            seen: Default::default(),
        }
    }

    fn holds(&self, dir: &str) -> bool {
        if let Some(v) = self.seen.lock().ok().and_then(|m| m.get(dir).copied()) {
            return v;
        }
        let v = self.globs.matches(&format!("{dir}/"));
        if let Ok(mut m) = self.seen.lock() {
            m.insert(dir.to_string(), v);
        }
        v
    }
}

/// Installed dependencies, environments and other people's code (the role `vendored`).
/// Not `build/`, `dist/` or `env/`, which can hold the project's own config
/// (`build/package/Dockerfile`).
static VENDORED: LazyLock<DirRole> = LazyLock::new(|| DirRole::new("vendored"));
/// Directories that hold someone else's code, generated code or an environment (the role
/// `non-sources`).
static NON_SOURCES: LazyLock<DirRole> = LazyLock::new(|| DirRole::new("non-sources"));

/// Where the outside mirror (§8.6) keeps its copy of a file the agent wrote outside the
/// repository: `_outside/<absolute path>`.
pub const OUTSIDE_DIR: &str = "_outside";

/// Whether `glob`, as detection uses it, reaches `path`. A wildcard behaves as a shell's does
/// (`ls *`): it never steps into a hidden directory (a name starting with `.`) nor names a hidden
/// file, and neither does it step into installed dependencies, an environment or someone else's
/// code (the role `vendored`: `node_modules`, `venv`, `site-packages`, `vendor`, `third_party`,
/// `*.egg-info`, …). A glob reaches one only by naming it: `.github/workflows/*.yml`
/// reaches `.github/`, `**/Dockerfile` does not reach `.devcontainer/Dockerfile`, and
/// `**/compose*.yaml` neither `.forge/rules/compose-ports.yaml` nor an unignored
/// `venv/lib/x/compose.yaml`. A hidden file is reached by a glob whose last segment starts with a
/// `.` (`.env.*`, `.spectral.yaml`). Ignored files are not in the list at all.
pub fn reaches(glob: &str, path: &str) -> bool {
    // a copy in the outside mirror is a file the agent wrote outside the repository, wherever it
    // was (`/tmp/.x/probe.py`): the rules follow the agent (§8.6), so only its name is judged
    if let Some(abs) = path
        .strip_prefix(OUTSIDE_DIR)
        .and_then(|r| r.strip_prefix('/'))
    {
        let name = abs.rsplit('/').next().unwrap_or("");
        return !name.starts_with('.')
            || glob.rsplit('/').next().is_some_and(|l| l.starts_with('.'));
    }
    let named: Vec<&str> = glob.split('/').collect();
    let mut dirs: Vec<&str> = path.split('/').collect();
    let name = dirs.pop().unwrap_or("");
    let shut = |d: &str| d.starts_with('.') || VENDORED.holds(d);
    dirs.iter().all(|d| !shut(d) || named.contains(d))
        && (!name.starts_with('.') || named.last().is_some_and(|l| l.starts_with('.')))
}

/// Generated modules (the role `generated-sources`: protobuf's `*_pb2.py`, …), from the
/// built-in packs' definitions.
static GENERATED: LazyLock<forge_packs::glob::Globs> = LazyLock::new(|| {
    let defs = forge_packs::roles::builtin();
    forge_packs::glob::Globs::new(&forge_packs::roles::default_patterns(
        defs,
        "generated-sources",
    ))
});

/// A path inside a vendored, generated or environment directory (the role `non-sources`), a
/// `.git` directory, `.forge/` or `.claude/`, or a generated module (the role
/// `generated-sources`).
pub fn is_vendored(path: &str) -> bool {
    if GENERATED.matches(path) {
        return true;
    }
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    if parts
        .first()
        .is_some_and(|p| *p == ".forge" || *p == ".claude")
    {
        return true;
    }
    parts.iter().any(|d| *d == ".git" || NON_SOURCES.holds(d))
}

/// The top-level keys of a YAML text's first document, when it is a mapping (none when it
/// does not parse: a template that only renders to YAML is not YAML).
pub fn first_document_keys(text: &str) -> BTreeSet<String> {
    use saphyr_parser::{Event, Parser};
    let mut keys = BTreeSet::new();
    let mut depth = 0usize;
    let mut expect_key = false;
    let mut is_map = false;
    let mut docs = 0;
    for item in Parser::new_from_str(text) {
        let Ok((event, _)) = item else {
            return BTreeSet::new();
        };
        match event {
            Event::DocumentStart(_) => {
                docs += 1;
                if docs > 1 {
                    break;
                }
            }
            Event::DocumentEnd => break,
            Event::MappingStart(..) => {
                if depth == 0 {
                    is_map = true;
                    expect_key = true;
                } else if depth == 1 {
                    expect_key = !expect_key;
                }
                depth += 1;
            }
            Event::SequenceStart(..) => {
                if depth == 1 {
                    expect_key = !expect_key;
                }
                depth += 1;
            }
            Event::MappingEnd | Event::SequenceEnd => depth = depth.saturating_sub(1),
            Event::Scalar(v, ..) => {
                if depth == 1 && is_map {
                    if expect_key && !v.is_empty() {
                        keys.insert(v.to_string());
                    }
                    expect_key = !expect_key;
                }
            }
            Event::Alias(_) => {
                if depth == 1 {
                    expect_key = !expect_key;
                }
            }
            _ => {}
        }
    }
    if is_map { keys } else { BTreeSet::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_top_keys() {
        let k = first_document_keys(
            "# c\napiVersion: v1\nkind: Pod\nspec:\n  a: &x 1\n  b: *x\nlist:\n  - 1\n---\nother: 1\n",
        );
        assert_eq!(
            k.into_iter().collect::<Vec<_>>(),
            ["apiVersion", "kind", "list", "spec"]
        );
        assert!(first_document_keys("- a\n- b\n").is_empty());
        assert!(first_document_keys("a: [b\n").is_empty());
    }

    #[test]
    fn wildcards_reach_hidden_and_vendored_directories_only_by_name() {
        // named: reached
        assert!(reaches(
            ".github/workflows/*.yml",
            ".github/workflows/ci.yml"
        ));
        assert!(reaches(
            "**/.github/workflows/*.yml",
            "pkg/.github/workflows/ci.yml"
        ));
        assert!(reaches(".devcontainer/**", ".devcontainer/Dockerfile"));
        assert!(reaches(".spectral.yaml", ".spectral.yaml"));
        assert!(reaches(".env.*", ".env.local"));
        assert!(reaches("node_modules/.bin/tsc", "node_modules/.bin/tsc"));
        assert!(reaches("**/compose*.yaml", "deploy/compose.yaml"));
        assert!(reaches("**/Dockerfile", "Dockerfile"));
        // by a wildcard: not reached
        assert!(!reaches(
            "**/compose*.yaml",
            ".forge/rules/compose-ports.yaml"
        ));
        assert!(!reaches(
            "**/compose*.yaml",
            ".forge/packs/acme/init/compose.yaml"
        ));
        assert!(!reaches("**/Dockerfile", ".devcontainer/Dockerfile"));
        assert!(!reaches("**/Dockerfile", ".claude/worktrees/x/Dockerfile"));
        assert!(!reaches("**/compose*.yaml", "venv/lib/x/compose.yaml"));
        assert!(!reaches("**/package.json", "node_modules/x/package.json"));
        assert!(!reaches("**/*.yml", ".pre-commit-config.yml"));
        assert!(!reaches("**/pyproject.toml", "pkg.egg-info/pyproject.toml"));
        // a copy in the outside mirror: judged by its name alone
        assert!(reaches(
            "**/*.py",
            "_outside/private/var/.tmpAB12/scratch/stress.py"
        ));
        assert!(!reaches("**/*.py", "_outside/tmp/.hidden.py"));
        // the project's own build and dist directories stay reachable
        assert!(reaches("**/Dockerfile", "build/package/Dockerfile"));
        assert!(reaches("**/compose*.yaml", "dist/compose.yaml"));
    }

    #[test]
    fn vendored() {
        assert!(is_vendored("node_modules/a.py"));
        assert!(is_vendored("a/b_pb2.py"));
        assert!(is_vendored(".forge/x.py"));
        assert!(!is_vendored("src/app.py"));
        assert!(is_vendored("pkg.egg-info/x.py"));
    }
}

//! `condor` (rule `python/no-dead-code`): the declared condor on the unit as it is, and every finding in a file the
//! change touched, old or new; in another file, only what the change left unused there (a function whose last
//! caller the change removed), from a second run on a copy of the tree as it was at the base, made only when condor
//! reports something outside the changed files ([`super::whole`]).
//!
//! - With no change (the whole project) every finding counts.
//! - What fails is decided by kind and name, not by condor's confidence: an unused import, unreachable code, an
//!   unused private name (a leading `_`) and, in an application, an unused top-level function or class. The rest
//!   (public methods, which may override a framework's, classes nested in a class like `class Meta`, public
//!   variables, attributes and properties) is advice, given only when nothing fails.
//! - Unused imports are left to another tool (the data's `left_to`: ruff's F401) when that tool is resolved for
//!   this call.
//! - What is Python's here is the data `condor`: the kinds that are code, the roles not scanned, the config tables,
//!   the names a framework calls (`pytest_*`), the kinds left to another tool.
//! - A Python library (its `pyproject.toml` names a project with a build backend, no scripts, and classifiers that
//!   are not `Private ::`) is used from outside: only its private names and unused imports count.
//! - The project's own `[tool.condor]` or `[tool.vulture]` applies; Forge's excludes are added to its `exclude`,
//!   since condor's `--exclude` replaces it.
//! - condor that rejects its options, prints what is not its JSON, or meets a file it cannot parse in only one of
//!   the tree and its base is a note for the person; the check then passes.

use std::path::Path;

use forge_core::world::proc::Invocation;
use forge_sdk::action::{ActionResponse, Attribution, Location, NoteKind, Severity, ToolSlot};
use forge_sdk::files::FileView;
use forge_sdk::{Registry, kind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::whole::{Located, base_tree, counted, role_dirs, walk};
use crate::support::tools::{invocation, run};
use crate::support::{Answer, Call, ExtError, candidate, note, regex, respond};

/// The data the code reads.
const DATA: &str = "condor";

/// The tool.
const CONDOR: &str = "condor";

/// What the agent reads after a finding of code left unused.
const UNUSED_HINT: &str = "use it where the request needs it, otherwise remove it. If it is used dynamically (a framework hook, an entry point), ask the user.";

/// condor's exit codes: nothing found, findings, files it could not parse (with its JSON).
const EXIT_CLEAN: i32 = 0;
const EXIT_FOUND: i32 = 3;
const EXIT_UNPARSED: i32 = 1;

/// Registers `condor`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("condor", |req, ports| respond(req, ports, check)).data::<CondorData>(DATA);
}

/// `data/condor.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CondorData {
    /// The kinds of condor that are code.
    kinds: Vec<String>,
    /// The file roles condor does not scan.
    excluded_roles: Vec<String>,
    /// The `pyproject.toml` tables condor reads its config from (dotted), the first that has a key giving it.
    config_tables: Vec<String>,
    /// Function name prefixes a framework calls by name: their findings are dropped.
    called_by_name: Vec<String>,
    /// Kinds another rule's tool reports.
    left_to: Vec<LeftTo>,
}

/// Kinds another rule's tool reports, when that tool can run (its `rule` and `op` say which; the request tells only
/// whether the tool is resolved).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
struct LeftTo {
    /// The tool.
    tool: String,
    /// The kinds it reports.
    kinds: Vec<String>,
}

/// Whether a finding's code is used from outside the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// An application: only the project itself uses its names.
    Application,
    /// A published library: its public names are its API.
    Library,
}

/// Whether a class is defined in a class's body (`class Meta`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nesting {
    /// At the top of a module, or in a function.
    Top,
    /// In a class's body.
    InClass,
}

/// One condor finding.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    path: String,
    line: u32,
    kind: String,
    name: String,
    message: String,
    nesting: Nesting,
}

impl Hit {
    /// A private name: a leading `_`, not a dunder.
    fn private(&self) -> bool {
        let last = self.name.rsplit('.').next().unwrap_or(&self.name);
        last.starts_with('_') && !(last.starts_with("__") && last.ends_with("__"))
    }

    /// Whether the finding fails the check (module docs).
    fn blocks(&self, used: Use) -> bool {
        match self.kind.as_str() {
            "import" | "unreachable_code" => true,
            "function" => used == Use::Application || self.private(),
            // a framework reads the classes nested in a class (`class Meta`): condor cannot see it
            "class" => (used == Use::Application && self.nesting == Nesting::Top) || self.private(),
            "method" | "variable" | "attribute" => self.private(),
            _ => false,
        }
    }

    /// What the agent reads.
    fn text(&self) -> String {
        if self.kind == "unreachable_code" {
            // "unreachable code after 'return'", "unsatisfiable 'while' condition"
            let msg = regex!(r"'([^']*)'").replace_all(&self.message, "`$1`");
            return format!("{msg}: remove it.");
        }
        format!("{} `{}` is unused: {UNUSED_HINT}", self.kind.replace('_', " "), self.name)
    }
}

impl Located for Hit {
    fn path(&self) -> &str {
        &self.path
    }

    fn key(&self) -> String {
        format!("{} {}", self.kind, self.name)
    }

    fn line(&self) -> u32 {
        self.line
    }
}

/// One scan: the findings, and the files condor could not parse.
#[derive(Debug, Default)]
struct Scan {
    hits: Vec<Hit>,
    unparsed: Vec<String>,
}

/// Why a scan said nothing about the code.
enum NoScan {
    /// condor ran and failed, or its output is not its JSON.
    Failed(String),
    /// Something else stopped it.
    Error(ExtError),
}

impl From<ExtError> for NoScan {
    fn from(e: ExtError) -> NoScan {
        NoScan::Error(e)
    }
}

fn check(call: &Call<'_>) -> Answer {
    let data: CondorData = call.data(DATA)?;
    let skip = role_dirs(call, &data.excluded_roles)?;
    let unit = call.req.unit_dir();
    let now = match scan(call, &data, &skip, &unit) {
        Ok(s) => s,
        Err(n) => return no_scan(n, ""),
    };
    let mut notes = Vec::new();
    let mut hits = match call.change() {
        Some(change) if !now.hits.iter().all(|h| call.is_changed(&h.path)) => {
            let dest = call.req.tmp.join("condor-base");
            let files = walk(call, &skip, is_source)?;
            base_tree(call, &dest, &files, is_source)?;
            let base = match scan(call, &data, &[], &dest) {
                Ok(s) => s,
                Err(n) => return no_scan(n, " (on the tree as it was at the base)"),
            };
            if now.unparsed != base.unparsed {
                let mut files: Vec<String> = now
                    .unparsed
                    .iter()
                    .chain(&base.unparsed)
                    .filter(|f| !(now.unparsed.contains(f) && base.unparsed.contains(f)))
                    .cloned()
                    .collect();
                files.dedup();
                return Ok(ActionResponse::ran(Vec::new(), Attribution::SelfAttributed).with_note(note(
                    NoteKind::NotEnforced,
                    format!(
                        "not checked: condor could not parse {} in one of the tree and its base, so their findings cannot be compared",
                        files.join(", ")
                    ),
                )));
            }
            let gone = |p: &str| change.deleted.iter().any(|d| d == p);
            counted(&now.hits, &base.hits, &|p| call.is_changed(p), &gone)
        }
        _ => {
            if !now.unparsed.is_empty() {
                notes.push(note(
                    NoteKind::Machine,
                    format!("condor could not parse {}: what it uses was not counted", now.unparsed.join(", ")),
                ));
            }
            now.hits
        }
    };
    for h in hits.iter_mut().filter(|h| h.kind == "class") {
        let source = call.read(&h.path)?.unwrap_or_default();
        h.nesting = if in_class_body(&source, h.line) { Nesting::InClass } else { Nesting::Top };
    }
    // another tool reports them when it can run (ruff's F401): not twice
    for l in &data.left_to {
        if matches!(call.req.tools.get(&l.tool), Some(ToolSlot::Resolved(_))) {
            hits.retain(|h| !l.kinds.contains(&h.kind));
        }
    }
    let used = library(call.unit())?;
    let (blocking, advice): (Vec<Hit>, Vec<Hit>) = hits
        .into_iter()
        .filter(|h| data.kinds.contains(&h.kind))
        .filter(|h| in_scope(call, &h.path))
        // a framework calls them by name (pytest's hooks)
        .filter(|h| !(h.kind == "function" && data.called_by_name.iter().any(|p| h.name.starts_with(p))))
        // a library's public names are used from outside
        .filter(|h| used == Use::Application || h.blocks(Use::Library))
        .partition(|h| h.blocks(used));
    let (shown, severity) = if blocking.is_empty() { (advice, Severity::Advice) } else { (blocking, Severity::Error) };
    let found = shown
        .iter()
        .map(|h| candidate(Location::Line { file: h.path.clone(), line: h.line.max(1) }, h.text(), severity))
        .collect();
    let mut response = ActionResponse::ran(found, Attribution::SelfAttributed);
    response.notes = notes;
    Ok(response)
}

/// The response of a scan that said nothing; `at` says which tree.
fn no_scan(n: NoScan, at: &str) -> Answer {
    match n {
        NoScan::Error(e) => Err(e),
        NoScan::Failed(why) => Ok(ActionResponse::ran(Vec::new(), Attribution::SelfAttributed)
            .with_note(note(NoteKind::ForgeFailure, format!("{why}{at}")))),
    }
}

/// Whether a finding's file is one the rule judges: in the whole project, one of the run's files; in a change, a
/// changed file only when it is one of them (an unchanged file's scope is not in the request), never a stub.
fn in_scope(call: &Call<'_>, path: &str) -> bool {
    if path.ends_with(".pyi") {
        return false;
    }
    let listed = call.files().iter().any(|f| f == path);
    match call.change() {
        None => listed,
        Some(_) => listed || !call.is_changed(path),
    }
}

/// A Python source, or the config condor reads.
fn is_source(f: &str) -> bool {
    f.ends_with(".py") || f.ends_with(".pyi") || f == "pyproject.toml"
}

/// condor on the tree at `root` (absolute), `skip` the unit-relative directories it does not scan.
fn scan(call: &Call<'_>, data: &CondorData, skip: &[String], root: &Path) -> Result<Scan, NoScan> {
    let tree = FileView::new(root);
    let config = Config::read(&tree, &data.config_tables).map_err(NoScan::Error)?;
    let inv: Invocation = invocation(call.req, CONDOR)?.args(["--format", "json"]).args(config.args(root, skip)).cwd(root);
    let out = run(call.ports, CONDOR, &inv)?;
    let unparsed = unparsed(&out.stderr, root);
    let json = out.exited_with(&[EXIT_CLEAN, EXIT_FOUND]) || (out.exited_with(&[EXIT_UNPARSED]) && !unparsed.is_empty());
    if !json {
        return Err(NoScan::Failed(format!("not checked: {}", out.failed())));
    }
    let hits = parse_json(&out.stdout, root)
        .map_err(|why| NoScan::Failed(format!("not checked: condor's output could not be read: {why}")))?;
    Ok(Scan { hits, unparsed })
}

/// The project's condor config that Forge must know: whether it names the paths to scan, and its excludes (which
/// `--exclude` replaces).
#[derive(Debug, Default)]
struct Config {
    paths: Vec<String>,
    exclude: Vec<String>,
}

impl Config {
    fn read(tree: &FileView, tables: &[String]) -> Result<Config, ExtError> {
        let Some(doc) = tree.read_text("pyproject.toml")?.and_then(|t| crate::support::formats::toml(&t)) else {
            return Ok(Config::default());
        };
        let tables: Vec<&Value> = tables.iter().filter_map(|n| n.split('.').try_fold(&doc, |t, k| t.get(k))).collect();
        let list = |k: &str| -> Vec<String> {
            match tables.iter().find_map(|t| t.get(k)) {
                Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
                Some(Value::String(s)) => vec![s.clone()],
                _ => Vec::new(),
            }
        };
        Ok(Config { paths: list("paths"), exclude: list("exclude") })
    }

    /// condor's arguments for the tree at `root` (absolute), `skip` the unit-relative directories not scanned.
    /// Patterns are matched against absolute paths, anchored at the tree, so a repository that lives under a
    /// directory named like one is still scanned.
    fn args(&self, root: &Path, skip: &[String]) -> Vec<String> {
        let r = root.display().to_string();
        let mut exclude = self.exclude.clone();
        let anchored = |d: &str| [format!("{r}/{d}/*"), format!("{r}/*/{d}/*")];
        let patterns = anchored(".git")
            .into_iter()
            .chain(skip.iter().map(|d| format!("{r}/{d}/*")))
            .chain(anchored(".claude/worktrees"))
            .chain(anchored(".forge"));
        for p in patterns {
            if !exclude.contains(&p) {
                exclude.push(p);
            }
        }
        let mut a = vec!["--exclude".to_owned(), exclude.join(",")];
        if self.paths.is_empty() {
            a.push(".".to_owned());
        }
        a
    }
}

/// condor's JSON (an array of findings) as hits, paths relative to `root`.
fn parse_json(text: &str, root: &Path) -> Result<Vec<Hit>, String> {
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("its output is not the JSON it prints ({e})"))?;
    let arr = v.as_array().ok_or("its output is not a list of findings")?;
    let roots = [root.display().to_string(), std::fs::canonicalize(root).map(|p| p.display().to_string()).unwrap_or_default()];
    let mut out = Vec::new();
    for f in arr {
        let s = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let mut path = s("path");
        for r in roots.iter().filter(|r| !r.is_empty()) {
            if let Some(rest) = path.strip_prefix(&format!("{r}/")) {
                path = rest.to_owned();
            }
        }
        while let Some(rest) = path.strip_prefix("./") {
            path = rest.to_owned();
        }
        let line = f.get("line").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
        out.push(Hit { path, line, kind: s("kind"), name: s("name"), message: s("message"), nesting: Nesting::Top });
    }
    Ok(out)
}

/// The files a run says it could not parse (`path:line: message` on stderr).
fn unparsed(stderr: &str, root: &Path) -> Vec<String> {
    let prefix = format!("{}/", root.display());
    let mut out: Vec<String> = Vec::new();
    for l in stderr.lines() {
        if let Some(c) = regex!(r"^(.+?\.pyi?):[0-9]+: ").captures(l) {
            let p = c[1].strip_prefix(&prefix).unwrap_or(&c[1]).to_owned();
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Whether the definition at `line` (1-based) of `source` is in a class's body: the first block above it with less
/// indentation is a `class` (a `def` in between: it is not).
fn in_class_body(source: &str, line: u32) -> bool {
    let lines: Vec<&str> = source.lines().collect();
    let Some(at) = usize::try_from(line).ok().and_then(|l| l.checked_sub(1)) else { return false };
    let Some(here) = lines.get(at) else { return false };
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut level = indent(here);
    for l in lines[..at].iter().rev() {
        let t = l.trim_start();
        if level == 0 {
            return false;
        }
        if t.is_empty() || t.starts_with('#') || indent(l) >= level {
            continue;
        }
        if t.starts_with("class ") || t.starts_with("class\t") {
            return true;
        }
        if t.starts_with("def ") || t.starts_with("async def ") {
            return false;
        }
        // `if`, `try`, `with`…: look further up
        level = indent(l);
    }
    false
}

/// Whether the unit publishes a Python library: its `pyproject.toml` names a project with a build backend, no
/// scripts, classifiers, none `Private ::`, and the unit has no `manage.py` at its top.
fn library(unit: &FileView) -> Result<Use, ExtError> {
    let Some(doc) = unit.read_text("pyproject.toml")?.and_then(|t| crate::support::formats::toml(&t)) else {
        return Ok(Use::Application);
    };
    let project = doc.get("project");
    let classifiers: Vec<&str> = project
        .and_then(|p| p.get("classifiers"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let published = project.and_then(|p| p.get("name")).is_some_and(Value::is_string)
        && doc.get("build-system").is_some()
        && project.is_some_and(|p| p.get("scripts").is_none() && p.get("gui-scripts").is_none())
        && !unit.is_file("manage.py")
        && !classifiers.is_empty()
        && !classifiers.iter().any(|c| c.starts_with("Private ::"));
    Ok(if published { Use::Library } else { Use::Application })
}

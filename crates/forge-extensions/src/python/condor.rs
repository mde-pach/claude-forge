//! `condor` (rule `python/no-dead-code`): the declared condor on the unit as it is, and every finding in a file the
//! change touched, old or new; in another file, only what the change left unused there (a function whose last
//! caller the change removed), from a second run on the tree as it was at the base, made only when condor reports
//! something outside the changed files ([`super::whole`]). That run reads the tree in place: each changed file is
//! given its base copy with `--shadow-file` (an empty file for one the change added), so nothing is copied.
//!
//! - With no change (the whole project) every finding counts.
//! - What fails is decided by kind and name, not by condor's confidence: an unused import, unreachable code, an
//!   unused private name (a leading `_`) and, in an application, an unused top-level function or class. The rest
//!   (public methods, which may override a framework's, classes nested in a class like `class Meta`, public
//!   variables, attributes and properties) is advice, given only when nothing fails.
//! - Unused imports are left to another rule (the data's `left_to`: python/lint's ruff F401) when that rule is
//!   active in the run for the unit (the request's `active_rules`).
//! - What is Python's here is the data `condor`: the kinds that are code, the roles not scanned, the config tables,
//!   the names a framework calls (`pytest_*`), the kinds left to another tool.
//! - A Python library (its `pyproject.toml` names a project with a build backend, no scripts, and classifiers that
//!   are not `Private ::`) is used from outside: only its private names and unused imports count.
//! - The project's own `[tool.condor]` or `[tool.vulture]` applies; Forge's excludes are added to its `exclude`,
//!   since condor's `--exclude` replaces it.
//! - condor runs as its tool file's `dead-code` operation and its reader reads the JSON; a run that could not scan
//!   (bad options, output that is not its JSON, only files it cannot parse) is a note for the person; the check
//!   then passes.

use std::path::Path;

use forge_core::keypath::Segments;
use forge_sdk::action::{ActionResponse, Attribution, Change, Location, Severity};
use forge_sdk::files::FileView;
use forge_sdk::tools::{RunDir, ToolCall};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::whole::{Located, counted, role_dirs};
use crate::support::{Answer, Call, ExtError, candidate, regex};

/// The data the code reads.
pub(crate) const DATA: &str = "condor";

/// The tool.
const CONDOR: &str = "condor";

/// What the agent reads after a finding of code left unused.
const UNUSED_HINT: &str = "use it where the request needs it, otherwise remove it. If it is used dynamically (a framework hook, an entry point), ask the user.";

/// `data/condor.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CondorData {
    /// The kinds of condor that are code.
    kinds: Vec<String>,
    /// The file roles condor does not scan.
    excluded_roles: Vec<String>,
    /// The `pyproject.toml` tables condor reads its config from (key paths), the first that has a key giving it.
    #[schemars(with = "Vec<String>")]
    config_tables: Vec<Segments>,
    /// Function name prefixes a framework calls by name: their findings are dropped.
    called_by_name: Vec<String>,
    /// Kinds another rule's tool reports.
    left_to: Vec<LeftTo>,
}

/// Kinds another rule's tool reports, when that rule is active in the run for the unit (its `tool` and `op` say
/// which run of it).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
struct LeftTo {
    /// The rule.
    rule: String,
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

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let data: CondorData = call.data(DATA)?;
    let skip = role_dirs(call, &data.excluded_roles)?;
    let unit = call.req.unit_dir();
    let config = Config::read(call.read("pyproject.toml")?, &data.config_tables);
    let now = scan(call, config.args(&unit, &skip))?;
    let mut hits = match call.change() {
        Some(change) if !now.iter().all(|h| call.is_changed(&h.path)) => {
            let config = Config::read(call.before("pyproject.toml")?, &data.config_tables);
            let mut args = shadows(call, change, &skip)?;
            args.extend(config.args(&unit, &skip));
            let base = scan(call, args)?;
            let gone = |p: &str| change.deleted().any(|d| d == p);
            counted(&now, &base, &|p| call.is_changed(p), &gone)
        }
        _ => now,
    };
    for h in hits.iter_mut().filter(|h| h.kind == "class") {
        let source = call.read(&h.path)?.unwrap_or_default();
        h.nesting = if in_class_body(&source, h.line) { Nesting::InClass } else { Nesting::Top };
    }
    // another rule reports them when it is active in this run (python/lint's ruff F401): not twice
    for l in &data.left_to {
        if call.req.active_rules.iter().any(|r| r.as_str() == l.rule) {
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
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// Whether a finding's file is one the rule judges: in the whole project, one of the run's files; in a change, a
/// changed file only when it is one of them, an unchanged one only when the unit lists it (a nested unit's file, an
/// excluded or ignored one is not this unit's: 03.22), never a stub.
fn in_scope(call: &Call<'_>, path: &str) -> bool {
    if path.ends_with(".pyi") {
        return false;
    }
    let run = call.files().iter().any(|f| f == path);
    match call.change() {
        None => run,
        Some(_) => run || (!call.is_changed(path) && call.req.listing.iter().any(|f| f == path)),
    }
}

/// A Python source, or the config condor reads.
fn is_source(f: &str) -> bool {
    f.ends_with(".py") || f.ends_with(".pyi") || f == "pyproject.toml"
}

/// The unit as it was at the base, for condor: each changed source of the unit (`skip` aside) read from its base
/// copy, or from an empty file when the base has none (an added file), as `--shadow-file` arguments.
fn shadows(call: &Call<'_>, change: &Change, skip: &[String]) -> Result<Vec<String>, ExtError> {
    let empty = call.req.tmp.join("condor-empty");
    let skipped = |f: &str| skip.iter().any(|d| forge_core::relpath::under(d, f));
    // a changed file still there is the unit's when the unit lists it; a deleted one is taken as the base had it
    let ours = |f: &String| !change.existing.contains(f) || call.req.listing.contains(f);
    let mut out = Vec::new();
    for f in change.changed.iter().filter(|f| is_source(f) && !skipped(f) && ours(f)) {
        let shadow = match change.base_copy(f) {
            Some(copy) => copy,
            None if change.existing.contains(f) => {
                if !empty.exists() {
                    std::fs::write(&empty, "").map_err(|source| ExtError::Write { path: empty.clone(), source })?;
                }
                empty.clone()
            }
            None => continue,
        };
        out.extend(["--shadow-file".to_owned(), f.clone(), shadow.display().to_string()]);
    }
    Ok(out)
}

/// condor on the unit with `args`: the tool file's `dead-code` operation, read by its reader (a run that could not
/// scan is a skip).
fn scan(call: &Call<'_>, args: Vec<String>) -> Result<Vec<Hit>, ExtError> {
    let run = ToolCall::new(CONDOR, "dead-code").args(args).dir(RunDir::Unit(String::new()));
    Ok(call
        .read_tool(&run)?
        .into_iter()
        .map(|f| Hit {
            path: f.file.clone().unwrap_or_default(),
            line: f.line.unwrap_or(0),
            kind: f.field("kind").to_owned(),
            name: f.field("name").to_owned(),
            message: f.message,
            nesting: Nesting::Top,
        })
        .collect())
}

/// The project's condor config that Forge must know: whether it names the paths to scan, and its excludes (which
/// `--exclude` replaces).
#[derive(Debug, Default)]
struct Config {
    paths: Vec<String>,
    exclude: Vec<String>,
}

impl Config {
    /// The config in `pyproject` (the file's text, `None`: no file).
    fn read(pyproject: Option<String>, tables: &[Segments]) -> Config {
        let Some(doc) = pyproject.and_then(|t| forge_core::toml_doc::parse(&t).ok()) else {
            return Config::default();
        };
        let tables: Vec<&Value> = tables.iter().filter_map(|t| t.get(&doc)).collect();
        let list = |k: &str| -> Vec<String> {
            match tables.iter().find_map(|t| t.get(k)) {
                Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
                Some(Value::String(s)) => vec![s.clone()],
                _ => Vec::new(),
            }
        };
        Config { paths: list("paths"), exclude: list("exclude") }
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

/// Whether the definition at `line` (1-based) of `source` is in a class's body: the first block above it with less
/// indentation is a `class` (a `def` in between: it is not).
fn in_class_body(source: &str, line: u32) -> bool {
    let lines: Vec<&str> = source.lines().collect();
    let Some(at) = usize::try_from(line).ok().and_then(|l| l.checked_sub(1)) else {
        return false;
    };
    let Some(here) = lines.get(at) else {
        return false;
    };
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
    let doc = unit.read_text("pyproject.toml")?.and_then(|t| forge_core::toml_doc::parse(&t).ok());
    let published = doc.as_ref().is_some_and(publishes) && !unit.is_file("manage.py");
    Ok(if published { Use::Library } else { Use::Application })
}

/// Whether a `pyproject.toml` names a project with a build backend, no scripts, and classifiers, none `Private ::`.
fn publishes(doc: &Value) -> bool {
    let Some(project) = doc.get("project") else { return false };
    let classifiers: Vec<&str> = project
        .get("classifiers")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let built = project.get("name").is_some_and(Value::is_string) && doc.get("build-system").is_some();
    let scripts = project.get("scripts").is_some() || project.get("gui-scripts").is_some();
    let public = !classifiers.is_empty() && !classifiers.iter().any(|c| c.starts_with("Private ::"));
    built && !scripts && public
}

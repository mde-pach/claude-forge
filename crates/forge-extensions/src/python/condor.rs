//! `condor` (rule `python/no-dead-code`): the declared condor on the unit as it is. What it finds is compared with
//! the base by its kind and name ([`Attribution::ByKey`]): every finding in a file the change touched counts, old or
//! new; in another file, only what the change left unused there (a function whose last caller the change removed). The
//! run at the base is made in the working tree ([`BaseRun::InPlace`]): condor reads each file the change touched as the
//! base had it (`--shadow-file`), a deleted one included.
//!
//! - With no change (the whole project) every finding counts.
//! - What fails is decided by kind and name, not by condor's confidence: an unused import, unreachable code, an
//!   unused private name (a leading `_`) and, in an application, an unused top-level function or class. The rest
//!   (public methods, which may override a framework's, classes nested in a class like `class Meta`, public
//!   variables, attributes and properties) is advice.
//! - Unused imports are left to another rule (the data's `left_to`: python/lint's ruff F401) when that rule is
//!   active in the run for the unit (the request's `active_rules`).
//! - What is Python's here is the data `condor`: the kinds that are code, the roles not scanned, the config tables,
//!   the names a framework calls (`pytest_*`), the kinds left to another tool.
//! - A published Python library (the fact [`LIBRARY`]: the pack's `libraries` decide, 03) is used from outside: only
//!   its private names and unused imports count.
//! - The project's own `[tool.condor]` or `[tool.vulture]` applies; Forge's excludes are added to its `exclude`,
//!   since condor's `--exclude` replaces it.
//! - condor runs as its tool file's `dead-code` operation and its reader reads the JSON; a run that could not scan
//!   (bad options, output that is not its JSON, only files it cannot parse) is a note for the person; the check
//!   then passes.

use std::path::Path;

use forge_core::keypath::Segments;
use forge_sdk::action::{ActionResponse, Attribution, BaseRun, Candidate, Location, SameAs, Severity};
use forge_sdk::tools::{RunDir, ToolCall};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::support::pyast;
use crate::support::{Answer, Call, ExtError, candidate, regex};

/// The data the code reads.
pub(crate) const DATA: &str = "condor";

/// The tool.
const CONDOR: &str = "condor";

/// The fact saying whether the unit is a published library.
const LIBRARY: &str = "python.library";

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
    /// Kinds another rule reports.
    left_to: Vec<LeftTo>,
}

/// Kinds another rule reports, when that rule is active in the run for the unit.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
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
    fn private(&self) -> bool {
        pyast::is_private(&self.name)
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

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let data: CondorData = call.data(DATA)?;
    let skip = call.role_dirs(&data.excluded_roles)?;
    let unit = call.req.unit_dir();
    let config = Config::read(call.read("pyproject.toml")?, &data.config_tables);
    let mut args = shadows(call);
    args.extend(config.args(&unit, &skip));
    let mut hits = scan(call, args)?;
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
    let used = if call.req.fact(LIBRARY)? == "yes" { Use::Library } else { Use::Application };
    let found = hits
        .into_iter()
        .filter(|h| data.kinds.contains(&h.kind))
        .filter(|h| in_scope(call, &h.path))
        // a framework calls them by name (pytest's hooks)
        .filter(|h| !(h.kind == "function" && data.called_by_name.iter().any(|p| h.name.starts_with(p))))
        // a library's public names are used from outside
        .filter(|h| used == Use::Application || h.blocks(Use::Library))
        .map(|h| {
            let severity = if h.blocks(used) { Severity::Error } else { Severity::Advice };
            let at = Location::Line { file: h.path.clone(), line: h.line.max(1), column: None };
            let same = SameAs { key: format!("{} {}", h.kind, h.name), about: Vec::new() };
            Candidate { same: Some(same), ..candidate(at, h.text(), severity) }
        })
        .collect();
    Ok(ActionResponse::ran(found, Attribution::ByKey(BaseRun::InPlace)))
}

/// Whether a finding's file is one the rule judges: in the whole project, one of the run's files; in a change, a
/// changed file only when it is one of them (or the change deleted it: the base run finds it), an unchanged one only
/// when the unit lists it (a nested unit's file, an excluded or ignored one is not this unit's: 03.22), never a stub.
fn in_scope(call: &Call<'_>, path: &str) -> bool {
    if path.ends_with(".pyi") {
        return false;
    }
    let run = call.files().iter().any(|f| f == path);
    match call.change() {
        None => run,
        Some(c) if c.is_changed(path) => run || !c.existing.contains(path),
        Some(_) => call.req.listing.iter().any(|f| f == path),
    }
}

/// condor's arguments to read the change's files as the base had them, in the run at the base: the sources and the
/// config. An empty file is one the base did not have.
fn shadows(call: &Call<'_>) -> Vec<String> {
    let read = |f: &str| f.ends_with(".py") || f.ends_with(".pyi") || f == "pyproject.toml";
    let files = call.req.as_base.iter().flatten().filter(|f| read(&f.file));
    files.flat_map(|f| ["--shadow-file".to_owned(), f.file.clone(), f.text.display().to_string()]).collect()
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

/// Whether the definition at `line` (from 1) of `source` is in a class's body (under an `if` there too), not in one
/// of its methods.
fn in_class_body(source: &str, line: u32) -> bool {
    let Some(module) = pyast::parse(source) else { return false };
    let root = module.root();
    let Some(at) = root.dfs().find(|n| (pyast::is_class(n) || pyast::is_def(n)) && pyast::starts_at(n, line)) else {
        return false;
    };
    at.ancestors().find(|a| pyast::is_class(a) || pyast::is_def(a)).is_some_and(|a| pyast::is_class(&a))
}

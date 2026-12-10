//! Provided values (06.151): another tool's operation run once per unit and run, from the unit's directory, its
//! output split into items; kept across runs with the identities of the files its `kept_by` globs match.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use forge_core::glob::{Dialect, Glob};
use forge_core::ids::ToolId;
use forge_core::template;
use forge_packs::ids::OpName;
use forge_packs::model::support::{Each, Provided, Tool};

use crate::ops::{OpCall, OpInputs, OpOutcome, bind_resolved};
use crate::resolve::ToolResolver;
use crate::unit::UnitView;

/// How long a provider may take: it may build what it answers from on its first run, and a hook waits for it.
const LIMIT: Duration = Duration::from_secs(60);

/// The items of `provided` for `spec` in `unit`, given the values already known (its environment's); a provider
/// that is unavailable or fails gives none, with a note in `notes`. One whose arguments name a value the unit has
/// not (no environment) is not run and gives none, silently.
pub(crate) fn items(
    resolver: &ToolResolver<'_>,
    unit: &dyn UnitView,
    (spec, provided): (&Tool, &Provided),
    values: &BTreeMap<String, Vec<String>>,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let Some(args) = provided.from.args.iter().map(|a| fill(a, values)).collect::<Option<Vec<String>>>() else {
        return Vec::new();
    };
    let gave_nothing =
        |why: &str| format!("{}: {} gave nothing ({why}); {} runs without it", spec.id, provided.from.tool, spec.id);
    let (Ok(tool), Ok(op)) = (ToolId::parse(&provided.from.tool), OpName::parse(&provided.from.op)) else {
        return Vec::new();
    };
    let resolved = match resolver.resolve(unit, &tool) {
        Ok(r) => r,
        Err(u) => {
            notes.push(gave_nothing(&u.to_string()));
            return Vec::new();
        }
    };
    let bound = match bind_resolved(resolver.specs(), resolved, &OpCall { tool, op, args }) {
        Ok(b) => b,
        Err(r) => {
            notes.push(gave_nothing(&r.to_string()));
            return Vec::new();
        }
    };
    let dir = unit.root().join(unit.dir());
    let inputs = OpInputs { cwd: Some(dir.clone()), timeout: Some(LIMIT), ..OpInputs::default() };
    let argv: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();
    // a relative glob is the unit directory's
    let globs: Vec<String> = provided
        .kept_by
        .iter()
        .flat_map(|g| expand(g, values))
        .map(|g| dir.join(g).to_string_lossy().into_owned())
        .collect();
    let key = format!("provided|{}|{}|{}", dir.display(), argv.join(" "), identities(&globs));
    let text = match resolver.versions().answer(&key) {
        Some(text) => text,
        None => match bound.run(&resolver.runner(), &inputs) {
            OpOutcome::Ran(out) if out.code() == Some(0) => {
                resolver.versions().keep(&key, &out.stdout);
                out.stdout
            }
            OpOutcome::Ran(out) => {
                let line = out.both().lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
                notes.push(gave_nothing(&format!("exit {}: {line}", out.code().unwrap_or(-1))));
                return Vec::new();
            }
            OpOutcome::Usage(u) => {
                notes.push(gave_nothing(&u.to_string()));
                return Vec::new();
            }
            OpOutcome::Failed(f) => {
                notes.push(gave_nothing(&f.to_string()));
                return Vec::new();
            }
        },
    };
    match provided.each {
        Each::Line => text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect(),
        Each::Whole => Some(text.trim().to_owned()).filter(|t| !t.is_empty()).into_iter().collect(),
    }
}

/// `word` with each placeholder given its value's first item; `None` when one has none.
fn fill(word: &str, values: &BTreeMap<String, Vec<String>>) -> Option<String> {
    if template::placeholders(word).iter().any(|n| values.get(*n).is_none_or(Vec::is_empty)) {
        return None;
    }
    Some(template::render(word, |n| values.get(n).and_then(|v| v.first().cloned())))
}

/// `glob` once per item of the value it names (its first placeholder); nothing when that value has no item.
fn expand(glob: &str, values: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    match template::placeholders(glob).first() {
        None => vec![glob.to_owned()],
        Some(n) => values
            .get(*n)
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let one: BTreeMap<String, Vec<String>> = [((*n).to_owned(), vec![item.clone()])].into();
                fill(glob, &values.iter().map(|(k, v)| (k.clone(), v.clone())).chain(one).collect())
            })
            .collect(),
    }
}

/// The identities of the files `globs` match (a wildcard only in the last segment), and of their directories:
/// what keeps an answer (06.151).
fn identities(globs: &[String]) -> String {
    let mut out = Vec::new();
    for g in globs {
        let path = Path::new(g);
        let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
            continue;
        };
        let id = |p: &Path| std::fs::metadata(p).map(|m| format!("{}:{}:{}", p.display(), m.size(), m.mtime()));
        out.push(id(dir).unwrap_or_else(|_| format!("{}:-", dir.display())));
        let Ok(glob) = Glob::new(name, Dialect::FILES) else { continue };
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut names: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        names.sort();
        for p in names {
            if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| glob.is_match(n))
                && let Ok(i) = id(&p)
            {
                out.push(i);
            }
        }
    }
    out.join(",")
}

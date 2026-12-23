//! Provided values (06.151): another tool's operation run once per unit and run, from the unit's directory, its
//! output split into items; kept across runs with the identities of the files its `kept_by` globs match.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use forge_core::glob::{Filling, GlobTemplate};
use forge_core::template::Template;
use forge_packs::model::support::{Each, Provided, Tool};
use forge_packs::model::tool_ops::ValueHole;

use crate::launch::KeptBy;
use crate::ops::{OpCall, OpInputs, bind_resolved};
use crate::resolve::ToolTable;
use crate::unit::UnitView;

/// How long a provider may take (06.165): it may build what it answers from on its first run, and a hook waits for it.
const LIMIT: Duration = Duration::from_secs(60);

/// The items of `provided` for `spec` in `unit`, given the values already known (its environment's); a provider
/// that is unavailable or fails gives none, with a note in `notes`. One whose arguments name a value the unit has
/// not (no environment) is not run and gives none, silently. The provider resolves through the table, like any
/// other tool (06.11).
pub(crate) fn items(
    table: &ToolTable<'_>,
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
    let call = OpCall { tool: provided.from.tool.clone(), op: provided.from.op.clone(), args };
    let resolved = match table.resolve(unit, &call.tool) {
        Ok(r) => r,
        Err(u) => {
            notes.push(gave_nothing(&u.to_string()));
            return Vec::new();
        }
    };
    let bound = match bind_resolved(table.specs(), resolved, &call) {
        Ok(b) => b,
        Err(r) => {
            notes.push(gave_nothing(&r.to_string()));
            return Vec::new();
        }
    };
    let dir = unit.root().join(unit.dir());
    let inputs =
        OpInputs { cwd: Some(dir.clone()), timeout: LIMIT, unit: Some(unit.dir().to_owned()), ..OpInputs::default() };
    let argv: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();
    // a relative glob is the unit directory's
    let globs: Vec<KeptBy> =
        kept(provided, values).map(|pattern| KeptBy::Glob { base: dir.clone(), pattern }).collect();
    let key = format!("provided|{}|{}|{}", dir.display(), argv.join(" "), crate::launch::identities(&globs));
    let text = match table.versions().answer(&key) {
        Some(text) => text,
        None => match bound.run(&table.runner(), &inputs).output() {
            Ok(out) if out.code() == Some(0) => {
                table.versions().keep(&key, &out.stdout);
                out.stdout
            }
            Ok(out) => {
                let why = bound.spec().failure(&out.stdout, &out.stderr);
                notes.push(gave_nothing(&format!("exit {}: {why}", out.code().unwrap_or(-1))));
                return Vec::new();
            }
            Err(note) => {
                notes.push(gave_nothing(&note.text));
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
fn fill(word: &Template<ValueHole>, values: &BTreeMap<String, Vec<String>>) -> Option<String> {
    word.try_fill(|h| first(values, h).map(Cow::from).ok_or(())).ok()
}

/// The first item of the value `hole` names.
fn first<'v>(values: &'v BTreeMap<String, Vec<String>>, hole: &ValueHole) -> Option<&'v str> {
    values.get(hole.as_str())?.first().map(String::as_str)
}

/// `glob` once per item of the value its first placeholder names, the first item of any other; nothing when one of
/// them has no item.
fn expand(glob: &GlobTemplate<ValueHole>, values: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let filled = |each: Option<(&ValueHole, &str)>| {
        let item = |h: &ValueHole| each.filter(|(n, _)| *n == h).map_or_else(|| first(values, h), |(_, i)| Some(i));
        let known = glob.holes().all(|h| item(h).is_some());
        known.then(|| glob.fill(|h| Filling::Text(item(h).unwrap_or_default().to_owned().into())).to_string())
    };
    match glob.holes().next() {
        None => filled(None).into_iter().collect(),
        Some(n) => values.get(n.as_str()).into_iter().flatten().filter_map(|i| filled(Some((n, i)))).collect(),
    }
}

/// The globs keeping `provided`'s answer, given the values (06.151): relative ones are the unit directory's.
fn kept<'a>(provided: &'a Provided, values: &'a BTreeMap<String, Vec<String>>) -> impl Iterator<Item = String> + 'a {
    provided.kept_by.iter().flat_map(|g| expand(g, values))
}

/// The globs keeping every provided value of `spec`, given its values.
pub(crate) fn kept_globs<'a>(
    spec: &'a Tool,
    values: &'a BTreeMap<String, Vec<String>>,
) -> impl Iterator<Item = String> + 'a {
    spec.provided.values().flat_map(|p| kept(p, values))
}

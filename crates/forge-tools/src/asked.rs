//! What a program is asked (03.68, 06.151): the lines an operation of another tool, or a command, prints from the unit's
//! directory, kept across runs until what they depend on (`kept_by`) changes; and the values a tool takes so.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::glob::{Filling, GlobTemplate};
use forge_core::ids::ToolId;
use forge_core::world::env::Env;
use forge_packs::model::support::{Asked, AskedKeep, AskedRun, Tool};
use forge_packs::model::tool_ops::ValueHole;

use crate::launch::{KeptBy, identities};
use crate::ops::{OpCall, OpInputs, bind_resolved};
use crate::output::ToolOutput;
use crate::resolve::ToolTable;
use crate::unit::UnitView;

/// How long what is asked may take (06.165): it may build what it answers from on its first run, and a hook waits for it.
const LIMIT: Duration = Duration::from_secs(60);

/// The user's configuration directory, where `kept_by` names a file of it.
const CONFIG_DIR: &str = "config_dir";

/// Values, by name, each a list of items (06.150).
pub(crate) type Values = BTreeMap<String, Vec<String>>;

/// The items of the first of `asked` that answers, for `spec` in `unit`, given the values already known (its
/// environment's); when none does, none, each with a note in `notes`. One whose words name a value the unit has not (no
/// environment) is not run, and says nothing. A tool asked resolves through the table, like any other (06.11).
pub(crate) fn items(
    table: &ToolTable<'_>,
    unit: &dyn UnitView,
    (spec, asked): (&Tool, &[Asked]),
    values: &Values,
    notes: &mut Vec<String>,
) -> Vec<String> {
    let mut why = Vec::new();
    for one in asked {
        match answer(table, unit, one, values) {
            Ok(text) => return lines(&text),
            Err(Some(said)) => why.push(format!("{}: {said}; {} runs without it", spec.id, spec.id)),
            Err(None) => {}
        }
    }
    notes.extend(why);
    Vec::new()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// What `asked` prints, kept; `Err`: why it gave nothing, `None` for one that is not asked here.
fn answer(
    table: &ToolTable<'_>,
    unit: &dyn UnitView,
    asked: &Asked,
    values: &Values,
) -> Result<String, Option<String>> {
    let place = (unit.root(), unit.dir());
    let op = match &asked.run {
        AskedRun::Operation(op) => op,
        AskedRun::Command(words) => {
            return printed(table, place, (asked, words, LIMIT), values, &|_| true).map_err(Some);
        }
    };
    let nothing = |why: &str| Some(format!("{} gave nothing ({why})", op.tool));
    let call = OpCall { tool: op.tool.clone(), op: op.op.clone(), args: Vec::new() };
    let resolved = table.resolve(unit, &call.tool).map_err(|u| nothing(&u.to_string()))?;
    let bound = bind_resolved(table.catalog(), resolved, &call).map_err(|r| nothing(&r.to_string()))?;
    if bound.lacks_a_value() {
        return Err(None);
    }
    let inputs = OpInputs {
        cwd: Some(unit.root().join(unit.dir())),
        timeout: LIMIT,
        unit: Some(unit.dir().to_owned()),
        ..OpInputs::default()
    };
    let argv: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();
    let run = || succeeded(bound.run(&table.runner(), &inputs).output().map_err(|note| note.text), Some(bound.spec()));
    kept(table, place, (asked, &argv, values), &|_| true, &run).map_err(|why| nothing(&why))
}

/// The path the command `asked` prints from the directory `place`, there: one line, relative to it or absolute (03.68).
/// Several lines are no answer: they do not say which.
pub fn path(table: &ToolTable<'_>, (root, dir): (&Path, &str), asked: &Asked, within: Duration) -> Option<PathBuf> {
    let AskedRun::Command(words) = &asked.run else { return None };
    let named = |text: &str| match lines(text).as_slice() {
        [line] => Some(root.join(dir).join(line)).filter(|path| path.exists()),
        _ => None,
    };
    let takes = |text: &str| named(text).is_some();
    named(&printed(table, (root, dir), (asked, words, within), &Values::new(), &takes).ok()?)
}

/// What the command `words` of `asked` prints, kept; `Err`: why it gave nothing.
fn printed(
    table: &ToolTable<'_>,
    (root, dir): (&Path, &str),
    (asked, words, within): (&Asked, &[String], Duration),
    values: &Values,
    takes: &dyn Fn(&str) -> bool,
) -> Result<String, String> {
    let run = || succeeded(command(table, words, &root.join(dir), within), None);
    let who = words.first().map(String::as_str).unwrap_or_default();
    kept(table, (root, dir), (asked, words, values), takes, &run).map_err(|why| format!("{who} gave nothing ({why})"))
}

/// The answer kept of `argv`, asked in the unit at `place`, while what `asked` is kept by is the same and it still
/// `takes`; else what `run` gives, kept when it `takes`: a failure is asked again.
fn kept(
    table: &ToolTable<'_>,
    (root, dir): (&Path, &str),
    (asked, argv, values): (&Asked, &[String], &Values),
    takes: &dyn Fn(&str) -> bool,
    run: &dyn Fn() -> Result<String, String>,
) -> Result<String, String> {
    let kept_by = kept_by(asked, (root, dir), table.env(), values);
    let (at, words) = (root.join(dir), argv.join(" "));
    let key = format!("asked|{}|{words}|{}", at.display(), identities(&kept_by, table.env()));
    if let Some(text) = table.versions().answer(&key).filter(|text| takes(text)) {
        return Ok(text);
    }
    let text = run()?;
    if takes(&text) {
        table.versions().keep(&key, &text);
    }
    Ok(text)
}

/// What a run that ended well printed; `Err`: how it ended, with what `spec` reads as its errors.
fn succeeded(out: Result<ToolOutput, String>, spec: Option<&Tool>) -> Result<String, String> {
    let out = out?;
    if out.code() == Some(0) {
        return Ok(out.stdout);
    }
    let why = forge_packs::model::support::failure(spec.and_then(|s| s.errors.as_ref()), &out.stdout, &out.stderr);
    Err(format!("exit {}: {why}", out.code().unwrap_or(-1)))
}

/// The output of the command `words` in `dir`, launched as the tool of its name when Forge has one (06.44); `Err`: it
/// gave none.
pub fn command(table: &ToolTable<'_>, words: &[String], dir: &Path, within: Duration) -> Result<ToolOutput, String> {
    let program = words.first().map(String::as_str).unwrap_or_default();
    let tool = ToolId::parse(program).map_err(|e| e.to_string())?;
    let runner = table.runner();
    let inv = match table.catalog().tool(&tool) {
        Some(spec) => runner.invocation(spec, words),
        None => runner.plain(words),
    };
    runner.run(&tool, &inv.cwd(dir).timeout(within)).map_err(|e| e.to_string())
}

/// What the answer of `asked` depends on in the unit at `dir` of `root`, given the values it names: a relative file is
/// looked for in the unit and in every directory above it.
pub(crate) fn kept_by(asked: &Asked, (root, dir): (&Path, &str), env: &Env, values: &Values) -> Vec<KeptBy> {
    let mut out = Vec::new();
    for keep in &asked.kept_by {
        match keep {
            AskedKeep::Variable(name) => out.push(KeptBy::Variable(name.clone())),
            AskedKeep::Variables(prefix) => out.push(KeptBy::Variables(prefix.clone())),
            AskedKeep::Files(glob) => {
                for pattern in expand(glob, env, values) {
                    out.extend(files(pattern, (root, dir), env));
                }
            }
        }
    }
    out
}

fn files(pattern: String, (root, dir): (&Path, &str), env: &Env) -> Vec<KeptBy> {
    if let Some(of_home) = pattern.strip_prefix("~/") {
        let glob = |base: PathBuf| KeptBy::Glob { base, pattern: of_home.to_owned() };
        return env.home_dir().map(glob).into_iter().collect();
    }
    if pattern.starts_with('/') {
        return vec![KeptBy::Glob { base: PathBuf::from("/"), pattern }];
    }
    let unit = root.join(dir);
    let above = unit.ancestors().take_while(|d| d.starts_with(root));
    above.map(|d| KeptBy::Glob { base: d.to_path_buf(), pattern: pattern.clone() }).collect()
}

/// `glob` once per item of the value its first placeholder names, the first item of any other; nothing when one of
/// them has no item.
fn expand(glob: &GlobTemplate<ValueHole>, env: &Env, values: &Values) -> Vec<String> {
    let of = |h: &ValueHole| match h.as_str() {
        CONFIG_DIR => env.user_config_dir().map(|d| vec![d.to_string_lossy().into_owned()]).unwrap_or_default(),
        name => values.get(name).cloned().unwrap_or_default(),
    };
    let filled = |each: Option<(&ValueHole, &str)>| {
        let item = |h: &ValueHole| match each.filter(|(n, _)| *n == h) {
            Some((_, item)) => Some(item.to_owned()),
            None => of(h).into_iter().next(),
        };
        let known = glob.holes().all(|h| item(h).is_some());
        known.then(|| glob.fill(|h| Filling::Text(item(h).unwrap_or_default().into())).to_string())
    };
    match glob.holes().next() {
        None => filled(None).into_iter().collect(),
        Some(n) => of(n).iter().filter_map(|i| filled(Some((n, i)))).collect(),
    }
}

/// What every value of `spec` depends on in the unit, given its values.
pub(crate) fn kept_of<'a>(
    spec: &'a Tool,
    unit: (&'a Path, &'a str),
    env: &'a Env,
    values: &'a Values,
) -> impl Iterator<Item = KeptBy> + 'a {
    spec.values.values().flatten().flat_map(move |asked| kept_by(asked, unit, env, values))
}

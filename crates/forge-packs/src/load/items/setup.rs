//! Capabilities and setups (spec 05).

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;
use serde_json::Value;

use super::action::op;
use super::{Env, Here};
use crate::ids::{ActionId, CapabilityId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::items::{AddsTo, Capability, DependencyRole, Offer, Setup, SetupAction, SetupStep};
use crate::model::package::PackageOf;
use crate::model::setup::{AddLines, SetValues, ValuePath};
use crate::wire::{capability as wc, setup as ws};

pub(super) fn capability(id: CapabilityId, f: &Found, w: wc::CapabilityFile, ctx: &mut Ctx<'_>) -> Option<Capability> {
    let file = &f.file.file.clone();
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Capability);
    let mut yields_to = Vec::new();
    for (i, y) in w.yields_to.iter().flatten().enumerate() {
        yields_to.extend(ctx.resolve::<CapabilityId>(y, file, ptr("/yields_to", i)));
    }
    Some(Capability {
        offer: Offer {
            id,
            description: w.description,
            relevant: w.relevant,
            threshold: w.threshold,
            deliver: w.deliver,
            text: w.text,
            yields_to,
        },
        provenance: f.provenance(),
        when,
        replaces: w.replaces.iter().flatten().filter_map(|r| CapabilityId::parse(r).ok()).collect(),
        moves: None,
    })
}

pub(super) fn setup(id: SetupId, (f, w): (&Found, ws::SetupFile), env: &Env<'_>, ctx: &mut Ctx<'_>) -> Option<Setup> {
    let file = &f.file.file;
    let here = Here { owner: &f.owner, file, env };
    let when = ctx.run(w.when.as_ref(), file, "/when".into(), Site::Setup);
    let mut seen: BTreeSet<ActionId> = BTreeSet::new();
    let actions = w
        .actions
        .iter()
        .enumerate()
        .filter_map(|(i, a)| Some((i, setup_action(a, ptr("/actions", i), (&here, f), &mut seen, ctx)?)))
        .collect::<Vec<(usize, SetupAction)>>();
    let adds_to = w.adds_to.as_ref().and_then(|a| adds_to(a, file, ctx));
    for (i, a) in &actions {
        let package = match &a.step {
            SetupStep::AddTool(_) => None,
            SetupStep::AddPackage(p) => Some(p),
            _ => continue,
        };
        let why = match (&adds_to, package) {
            (None, _) if w.adds_to.is_some() => continue,
            (None, _) => {
                "a setup that adds a package says to which dependencies, `adds_to: {<ecosystem>: dev}` (05.82)"
                    .to_owned()
            }
            (Some(to), Some(p)) if p.ecosystem != to.ecosystem => {
                format!("{p} is no package of {}, which `adds_to` names (05.83)", to.ecosystem)
            }
            _ => continue,
        };
        ctx.issues.error(file, ptr(&ptr("/actions", i), "add"), why);
    }
    Some(Setup {
        id,
        provenance: f.provenance(),
        title: w.title,
        order: w.order.unwrap_or(ORDER),
        when,
        why: w.why,
        actions: actions.into_iter().map(|(_, a)| a).collect(),
        templates: templates(f, ctx),
        replaces: w.replaces.iter().flatten().filter_map(|r| SetupId::parse(r).ok()).collect(),
        adds_to,
    })
}

/// `adds_to`, its ecosystem known.
fn adds_to(written: &IndexMap<String, DependencyRole>, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<AddsTo> {
    // the schema has one
    let (ecosystem, role) = written.first()?;
    Some(AddsTo { ecosystem: ctx.resolve(ecosystem, file, ptr("/adds_to", ecosystem))?, role: *role })
}

/// The texts beside a setup's `setup.yaml` (05.85).
fn templates(f: &Found, ctx: &mut Ctx<'_>) -> BTreeMap<String, String> {
    let mut texts = BTreeMap::new();
    for (path, template) in &f.templates {
        match std::str::from_utf8(template.content.as_bytes()) {
            Ok(text) => _ = texts.insert(path.clone(), text.to_owned()),
            Err(e) => ctx.issues.error(&template.file, "", format!("a file beside setup.yaml is text: {e} (05.85)")),
        }
    }
    texts
}

/// The order of a setup that gives none.
const ORDER: i64 = 100;

/// One action of a setup: its id unique in the setup, its `after` naming earlier actions, its step.
fn setup_action(
    a: &ws::Action,
    p: String,
    (here, f): (&Here<'_>, &Found),
    seen: &mut BTreeSet<ActionId>,
    ctx: &mut Ctx<'_>,
) -> Option<SetupAction> {
    let file = here.file;
    let id = a.id.as_deref().map(ActionId::parse).and_then(|id| match id {
        Ok(x) => {
            if !seen.insert(x.clone()) {
                ctx.issues.error(file, ptr(&p, "id"), format!("two actions are named {x}"));
            }
            Some(x)
        }
        Err(e) => {
            ctx.issues.error(file, ptr(&p, "id"), e.to_string());
            None
        }
    });
    let mut after = Vec::new();
    for (j, x) in a.after.iter().flatten().enumerate() {
        match ActionId::parse(x) {
            Ok(x) if seen.contains(&x) => after.push(x),
            _ => ctx.issues.error(file, format!("{p}/after/{j}"), format!("no earlier action is named {x}")),
        }
    }
    let when = ctx.run(a.when.as_ref(), file, ptr(&p, "when"), Site::SetupAction);
    let step = setup_step(a, &p, (here, f), ctx)?;
    Some(SetupAction { id, when, after, what: a.what.clone(), why: a.why.clone(), failed: a.failed.clone(), step })
}

/// An action's one step.
fn setup_step(a: &ws::Action, p: &str, (here, f): (&Here<'_>, &Found), ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    let file = here.file;
    // the schema has exactly one, and `creates`, `with` and `from` only beside theirs
    let mut steps = [
        a.set.as_ref().map(|s| set(s, &ptr(p, "set"), file, ctx)),
        a.lines.as_ref().map(|l| lines(l, &ptr(p, "lines"), file, ctx)),
        a.add.as_ref().map(|x| add(x, ptr(p, "add"), file, ctx)),
        a.create.as_ref().map(|c| create((c.as_str(), a.from.as_deref()), p, f, ctx)),
        a.run.as_ref().map(|r| run((r.as_str(), a), p, here, ctx)),
        a.delete.clone().map(|d| Some(SetupStep::Delete(d))),
    ];
    steps.iter_mut().find_map(Option::take)?
}

/// `set`: one file, whose name says its format, and the values it lacks (05.110).
fn set(
    written: &IndexMap<String, IndexMap<String, Value>>,
    p: &str,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<SetupStep> {
    // the schema has one
    let (name, values) = written.first()?;
    let p = ptr(p, name);
    let Some(format) = ctx.names.engine.format_of(name) else {
        let why = format!("{name} has no format: a config-formats entry for its name or extension gives it (03.59)");
        ctx.issues.error(file, p, why);
        return None;
    };
    if values.is_empty() {
        ctx.issues.error(file, p, "it names no value to set (05.110)");
        return None;
    }
    let place = |(path, value): (&String, &Value)| {
        let at = ValuePath::parse(path, format).and_then(|at| match at.refuses(value, format) {
            Some(why) => Err(why),
            None => Ok(at),
        });
        at.map_err(|why| ctx.issues.error(file, ptr(&p, path), format!("{why} (05.110)")))
            .ok()
            .map(|at| (at, value.clone()))
    };
    // every path is judged, not only up to the first refused
    let places: Vec<Option<(ValuePath, Value)>> = values.iter().map(place).collect();
    let values = places.into_iter().collect::<Option<_>>()?;
    Some(SetupStep::Set(SetValues { file: name.clone(), format, values }))
}

/// `lines`: its role known, `{path}` and `{dir}` only of a role's files (05.93).
fn lines(l: &AddLines, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    for (key, empty) in [("file", l.file.is_empty()), ("add", l.add.is_empty())] {
        if empty {
            ctx.issues.error(file, ptr(p, key), format!("`{key}` is empty (05.93)"));
        }
    }
    if let Some(role) = l.each.as_ref().filter(|r| !ctx.names.roles.contains(*r)) {
        ctx.issues.error(file, ptr(p, "each"), format!("no role {role} is loaded"));
    }
    if l.each.is_none() && l.file.iter().any(|f| f.holes().next().is_some()) {
        ctx.issues.error(file, ptr(p, "file"), "{path} and {dir} are of the files `each` names (05.93)");
    }
    Some(SetupStep::Lines(l.clone()))
}

/// `add`: a tool, or a package of an ecosystem (05.83).
fn add(written: &str, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    if !written.contains(':') {
        return ctx.resolve::<ToolId>(written, file, p).map(SetupStep::AddTool);
    }
    let package = PackageOf::try_from(written.to_owned()).map_err(|e| ctx.issues.error(file, p, e)).ok()?;
    Some(SetupStep::AddPackage(package))
}

/// `create`: the setup has the file's text (05.85).
fn create((path, from): (&str, Option<&str>), p: &str, f: &Found, ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    let text = from.unwrap_or(path);
    if !f.templates.contains_key(text) {
        let why = format!("no {text} beside setup.yaml: it holds the text of the file to create (05.85)");
        ctx.issues.error(&f.file.file, ptr(p, if from.is_some() { "from" } else { "create" }), why);
        return None;
    }
    Some(SetupStep::Create { file: path.to_owned(), from: text.to_owned() })
}

/// `run`: a tool's operation, or the pack's own code (05.111).
fn run((written, a): (&str, &ws::Action), p: &str, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    let (file, at) = (here.file, ptr(p, "run"));
    let Some((of, name)) = written.split_once('/') else {
        ctx.issues.error(file, at, format!("{written:?} is no `<tool>/<operation>` and no `forge/<name>` (05.111)"));
        return None;
    };
    if of == "forge" {
        if a.creates.is_some() {
            ctx.issues.error(file, ptr(p, "creates"), "`creates` is of a tool's operation (05.111)");
        }
        let code = ctx.code_ref::<kind::SetupAction>(name, here.owner, file, at)?;
        return Some(SetupStep::Extension { code, value: a.with.clone().unwrap_or_default() });
    }
    if a.with.is_some() {
        ctx.issues.error(file, ptr(p, "with"), "`with` is what `forge/<name>` is given (05.111)");
    }
    let tool = ctx.resolve::<ToolId>(of, file, at.clone())?;
    let op = op(&tool, (name, Some(0)), here, at, ctx)?;
    Some(SetupStep::Operation { tool, op, creates: a.creates.clone() })
}

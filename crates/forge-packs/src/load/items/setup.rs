//! Capabilities and setups (spec 05).

use std::collections::{BTreeMap, BTreeSet};

use super::action::op;
use super::{Env, Here};
use crate::ids::{ActionId, CapabilityId, SetupId, ToolId};
use crate::issues::ptr;
use crate::load::{Ctx, Found};
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::items::{Capability, Offer, Setup, SetupAction, SetupStep};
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
        .filter_map(|(i, a)| setup_action(a, ptr("/actions", i), (&here, f), &mut seen, ctx))
        .collect::<Vec<SetupAction>>();
    let needs = w.needs.as_ref().and_then(|n| {
        let ecosystem = ctx.resolve(&n.ecosystem, file, "/needs/ecosystem".into())?;
        Some(crate::model::items::Needs { ecosystem, role: n.role })
    });
    if needs.is_none() && actions.iter().any(|a| matches!(a.step, SetupStep::AddTool(_) | SetupStep::AddPackage { .. }))
    {
        ctx.issues.error(
            file,
            "/needs",
            "a setup that adds a tool's package declares `needs: {ecosystem, role}`: the dependencies the project adds (05.82)",
        );
    }
    Some(Setup {
        id,
        provenance: f.provenance(),
        title: w.title,
        order: w.order.unwrap_or(ORDER),
        when,
        why: w.why,
        actions,
        templates: templates(f, ctx),
        replaces: w.replaces.iter().flatten().filter_map(|r| SetupId::parse(r).ok()).collect(),
        needs,
    })
}

/// The texts of a setup's templates (05.85).
fn templates(f: &Found, ctx: &mut Ctx<'_>) -> BTreeMap<String, String> {
    let mut texts = BTreeMap::new();
    for (path, content) in &f.templates {
        match std::str::from_utf8(content.as_bytes()) {
            Ok(text) => _ = texts.insert(path.clone(), text.to_owned()),
            Err(e) => ctx.issues.error(&f.file.file, "", format!("the template {path} is not text: {e} (05.85)")),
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

/// An action's one step: a file edit as written, or a step whose tool, template, operation or extension resolves.
fn setup_step(a: &ws::Action, p: &str, (here, f): (&Here<'_>, &Found), ctx: &mut Ctx<'_>) -> Option<SetupStep> {
    let file = here.file;
    let edit = (a.toml.clone().map(SetupStep::Toml))
        .or_else(|| a.json.clone().map(SetupStep::Json))
        .or_else(|| a.yaml.clone().map(SetupStep::Yaml))
        .or_else(|| a.ini.clone().map(SetupStep::Ini))
        .or_else(|| a.ignore.clone().map(SetupStep::Ignore))
        .or_else(|| a.delete.clone().map(SetupStep::Delete));
    if let Some(SetupStep::Ignore(i)) = &edit
        && let Some(role) = i.per.as_ref().filter(|r| !ctx.names.roles.contains(*r))
    {
        ctx.issues.error(file, ptr(p, "ignore/per"), format!("no role {role} is loaded"));
    }
    if let Some(SetupStep::Ignore(i)) = &edit
        && i.per.is_none()
        && let Some(at) = i.file.iter().position(|f| f.holes().next().is_some())
    {
        ctx.issues.error(
            file,
            format!("{p}/ignore/file/{at}"),
            "{path} and {dir} are of the files `per` names (05.93)",
        );
    }
    if edit.is_some() {
        return edit;
    }
    if let Some(add) = &a.add {
        return match (&add.tool, &add.package, &add.version) {
            (Some(tool), None, None) => {
                ctx.resolve::<ToolId>(tool, file, format!("{p}/add/tool")).map(SetupStep::AddTool)
            }
            (None, Some(name), version) => {
                Some(SetupStep::AddPackage { name: name.clone(), version: version.clone().unwrap_or_default() })
            }
            _ => {
                ctx.issues.error(file, format!("{p}/add"), "`add` names a `tool`, or a `package` with its `version`");
                None
            }
        };
    }
    if let Some(t) = &a.template {
        if !f.templates.contains_key(&t.template) {
            ctx.issues.error(
                file,
                format!("{p}/template/template"),
                format!("the setup has no template {}", t.template),
            );
        }
        return Some(SetupStep::Template { file: t.file.clone(), template: t.template.clone() });
    }
    if let Some(o) = &a.operation {
        let tool = ctx.resolve::<ToolId>(&o.tool, file, format!("{p}/operation/tool"))?;
        let op = op(&tool, (&o.op, Some(0)), here, format!("{p}/operation/op"), ctx)?;
        return Some(SetupStep::Operation { tool, op, creates: o.creates.clone() });
    }
    if let Some(x) = &a.extension {
        return ctx
            .code_ref::<kind::SetupAction>(&x.name, here.owner, file, format!("{p}/extension/name"))
            .map(|code| SetupStep::Extension { code, value: x.value.clone() });
    }
    ctx.issues.error(file, p.to_owned(), "an action gives one step kind");
    None
}

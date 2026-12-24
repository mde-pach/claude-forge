//! `forge status`, `forge explain` and `forge diff` (11.17–11.24): one report, built once, rendered whole, for one
//! item, or as the change set's diffs.

use forge_core::output::{Note, NoteKind};
use forge_project::packs::Catalog;
use forge_project::packs::ids::Decidable;
use forge_project::packs::model::Provenance;

use crate::analysis::{Analysis, analyse};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::hook::NoteStore;
use crate::project::{HOT_PATH, Opened, Target, opened};
use crate::report::Report;
use crate::report::sources::{Sources, build};
use crate::writing::diff_text;
use forge_project::{Project, ProjectError};

/// How a report is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Render {
    /// Text, under headings.
    Text,
    /// One JSON object (`--json`).
    Json,
}

/// What a report does with the notes hooks recorded (11.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookNotes {
    /// Shown, then cleared: `forge status` as text.
    Take,
    /// Shown, kept: a report printed as JSON.
    Read,
    /// Not shown.
    Leave,
}

/// The notes a report shows beyond the plan's: recorded by hooks (as `hooks` says), ids that name nothing, setups
/// that could not be judged.
fn extra_notes(a: &Analysis<'_, '_, '_>, hooks: HookNotes) -> Result<Vec<Note>, AppError> {
    let store = NoteStore::of(&a.ctx.world.home, Some(&a.opened.repo));
    let hooks = match hooks {
        HookNotes::Take => store.taken(),
        HookNotes::Read => store.read(),
        HookNotes::Leave => Vec::new(),
    };
    let unknown = a.opened.stages.project().unknown_ids()?;
    // 03.72
    let unread = a.plan.facts().notes().into_iter().map(|n| format!("{}: {}", n.file, n.message));
    let config = unknown.iter().map(ToString::to_string).chain(unread).chain(a.setup_notes.iter().cloned());
    let all = (a.ctx.launcher.cloned().into_iter())
        .chain(hooks)
        .chain(config.map(|t| Note::new(NoteKind::Config, t)))
        .chain(crate::pipeline::env_notes(a.ctx.world))
        .chain(crate::pipeline::os_notes(a.plan))
        .chain(a.runner.host.failures());
    let mut notes = Vec::new();
    for n in all {
        forge_core::output::record(&mut notes, n);
    }
    Ok(notes)
}

/// The report of one analysed level.
pub(crate) fn report_of(
    a: &Analysis<'_, '_, '_>,
    hooks: HookNotes,
    audits: &crate::audit::Audits,
) -> Result<Report, AppError> {
    Ok(build(Sources {
        ctx: a.ctx,
        opened: a.opened,
        plan: a.plan,
        decisions: a.decisions,
        prepared: &a.prepared,
        table: a.table,
        servers: &a.servers,
        specs: a.tools.specs(),
        setups: &a.setups,
        notes: extra_notes(a, hooks)?,
        audits,
        environments: a.runner.units.environment_lines(),
        machine: a.machine,
    }))
}

fn print_report(ctx: &Context<'_>, report: &Report, render: Render) -> Result<(), AppError> {
    match render {
        Render::Text => ctx.out.print(&report.text())?,
        Render::Json => ctx.out.print(&format!("{}\n", pretty(&serde_json::Value::Object(report.json()))))?,
    }
    Ok(())
}

pub(crate) fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// `forge status`: every section of the level's report (11.19); exit 0 whenever the report is built (11.20). The
/// notes hooks recorded are printed, and cleared when printed as text (11.9).
pub fn status(ctx: &Context<'_>, target: Target, render: Render) -> Result<Exit, AppError> {
    let hooks = if render == Render::Text { HookNotes::Take } else { HookNotes::Read };
    let report =
        opened(ctx, (target, HOT_PATH), |o| analyse(ctx, o, |a| report_of(&a, hooks, &crate::audit::run(&a))))?
            .for_status();
    print_report(ctx, &report, render)?;
    Ok(Exit::Done)
}

/// `forge diff`: the `changes` and `drift` sections (11.23); exit 1 when there is either (11.24). Writes nothing.
/// Ids in `forge.yaml` that name nothing stop it (07.13).
pub fn diff(ctx: &Context<'_>, target: Target, render: Render) -> Result<Exit, AppError> {
    let (report, text, differs) = opened(ctx, (target, HOT_PATH), |o| {
        o.stages.project().refuse_unknown_ids()?;
        analyse(ctx, o, |a| {
            let cs = &a.prepared.changes;
            let differs = !cs.changes().is_empty() || !cs.drift().is_empty();
            Ok((report_of(&a, HookNotes::Leave, &crate::audit::Audits::new())?.diff(), diff_text(cs), differs))
        })
    })?;
    match render {
        Render::Text => ctx.out.print(&text)?,
        Render::Json => print_report(ctx, &report, render)?,
    }
    Ok(Exit::no_when(differs))
}

/// What `id` names in `catalog`, and the file it comes from.
fn provenance<'c>(catalog: &'c Catalog, id: &str) -> Option<&'c Provenance> {
    match catalog.decidable(id).ok().flatten()? {
        Decidable::Pack(p) => catalog.pack(&p).map(|p| &p.provenance),
        Decidable::Rule(r) => {
            catalog.rule(&r).map(|r| &r.provenance).or_else(|| catalog.policy(&r).map(|p| &p.provenance))
        }
        Decidable::Capability(c) => catalog.capability(&c).map(|c| &c.provenance),
        Decidable::Catalogue(c) => catalog.catalogue(&c).map(|c| &c.provenance),
        Decidable::Setup(s) => catalog.setup_provenance(&s),
    }
}

/// `forge explain <id>`: the item's file, then every section's entries about it (11.21). An id that names nothing
/// is `unknown id <id>`, exit 2; outside a git repository, a bundled item's file alone (11.22).
pub fn explain(ctx: &Context<'_>, target: Target, id: &str, render: Render) -> Result<Exit, AppError> {
    let project = match crate::project::project(ctx, target, HOT_PATH) {
        Err(AppError::Project(ProjectError::NotInRepository)) => {
            let bundled = Project::pack_tool(ctx.world, ctx.inventory(), false, HOT_PATH)?;
            let p = provenance(bundled.catalog()?, id).ok_or_else(|| AppError::UnknownId(id.to_owned()))?;
            let text = p.file.read(None).unwrap_or_default();
            print_file(ctx, p, &text, None, render)?;
            return Ok(Exit::Done);
        }
        other => other?,
    };
    project.with(|stages| {
        let o = &Opened::of(ctx.world, target, *stages)?;
        let p = provenance(o.stages.catalog()?, id).ok_or_else(|| AppError::UnknownId(id.to_owned()))?;
        let text = p.file.read(o.root()).unwrap_or_default();
        let report =
            analyse(ctx, o, |a| report_of(&a, HookNotes::Leave, &crate::audit::run(&a)))?.about(id, ctx.launcher);
        print_file(ctx, p, &text, Some(&report), render)
    })?;
    Ok(Exit::Done)
}

fn print_file(
    ctx: &Context<'_>,
    p: &Provenance,
    text: &str,
    report: Option<&Report>,
    render: Render,
) -> Result<(), AppError> {
    match render {
        Render::Text => {
            let mut out = format!("{}:\n{text}", p.file.shown());
            if !out.ends_with('\n') {
                out.push('\n');
            }
            if let Some(r) = report {
                out.push_str(&r.text());
            }
            ctx.out.print(&out)?;
        }
        Render::Json => {
            let mut obj = serde_json::Map::new();
            obj.insert("file".to_owned(), serde_json::Value::String(p.file.shown().to_owned()));
            obj.insert("text".to_owned(), serde_json::Value::String(text.to_owned()));
            obj.extend(report.map(Report::json).unwrap_or_default());
            ctx.out.print(&format!("{}\n", pretty(&serde_json::Value::Object(obj))))?;
        }
    }
    Ok(())
}

//! `forge status`, `forge explain` and `forge diff` (11.17–11.24): one report, built once, rendered whole, for one
//! item, or as the change set's diffs.

use forge_core::output::{Note, NoteKind};
use forge_packs::Origin;
use forge_packs::ids::Decidable;
use forge_packs::model::Provenance;
use forge_packs::{Catalog, FileTree};
use forge_tools::provision::{NetPolicy, Offline};

use crate::analysis::{Analysis, analyse};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Loaded, Target, catalog};
use crate::report::build::{Sources, build};
use crate::report::{Report, SectionKey};

/// How a report is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Render {
    /// Text, under headings.
    Text,
    /// One JSON object (`--json`).
    Json,
}

/// The network policy of a command that only reads (06.96: every other command is cache-only on the hot path).
pub(crate) const READ_ONLY: NetPolicy = NetPolicy::CacheOnly(Offline::HotPath);

/// The notes a report shows beyond the plan's: recorded by hooks (taken when `take`), ids that name nothing, tool
/// files forge-tools refused, setups that could not be judged.
fn extra_notes(a: &Analysis<'_, '_, '_>, take: bool) -> Vec<Note> {
    let mut notes: Vec<Note> = a.ctx.launcher.cloned().into_iter().collect();
    if take {
        notes.extend(a.ctx.notes.take(&a.loaded.repo));
    }
    let config = a
        .loaded
        .unknown_ids()
        .into_iter()
        .chain(a.tools.refused.iter().cloned());
    notes.extend(config.map(|t| Note::new(NoteKind::Config, t)));
    notes.extend(
        a.setup_notes
            .iter()
            .map(|t| Note::new(NoteKind::Config, t.clone())),
    );
    notes.extend(crate::pipeline::os_notes(a.plan));
    notes
}

/// The report of one analysed level.
pub(crate) fn report_of(
    a: &Analysis<'_, '_, '_>,
    take_notes: bool,
    audits: &crate::audit::Audits,
) -> Report {
    build(Sources {
        ctx: a.ctx,
        loaded: a.loaded,
        plan: a.plan,
        prepared: &a.prepared,
        table: a.table,
        specs: &a.tools.specs,
        setups: &a.setups,
        notes: extra_notes(a, take_notes),
        audits,
    })
}

fn print_report(
    ctx: &Context<'_>,
    report: &Report,
    keys: &[SectionKey],
    render: Render,
) -> Result<(), AppError> {
    match render {
        Render::Text => ctx.out.print(&report.text(keys))?,
        Render::Json => ctx
            .out
            .print(&format!("{}\n", pretty(&report.json(keys))))?,
    }
    Ok(())
}

pub(crate) fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// `forge status`: every section of the level's report (11.19); exit 0 whenever the report is built (11.20). The
/// notes hooks recorded are printed and cleared (11.9).
pub fn status(ctx: &Context<'_>, target: Target, render: Render) -> Result<Exit, AppError> {
    let loaded = Loaded::load(ctx, target)?;
    let report = analyse(ctx, &loaded, READ_ONLY, |a| {
        Ok(report_of(&a, true, &crate::audit::run(&a)))
    })?
    .for_status();
    print_report(ctx, &report, &SectionKey::ALL, render)?;
    Ok(Exit::Done)
}

/// `forge diff`: the `changes` and `drift` sections (11.23); exit 1 when there is either (11.24). Writes nothing.
/// Ids in `forge.yaml` that name nothing stop it (07.13).
pub fn diff(ctx: &Context<'_>, target: Target, render: Render) -> Result<Exit, AppError> {
    let loaded = Loaded::load(ctx, target)?;
    loaded.refuse_unknown_ids()?;
    let report = analyse(ctx, &loaded, READ_ONLY, |a| {
        Ok(report_of(&a, false, &crate::audit::Audits::new()))
    })?;
    match render {
        Render::Text => ctx.out.print(&report.diff_text())?,
        Render::Json => print_report(ctx, &report, &SectionKey::DIFF, render)?,
    }
    Ok(Exit::no_when(
        !report.changes.is_empty() || !report.drift.is_empty(),
    ))
}

/// What `id` names in `catalog`, and the file it comes from.
fn provenance<'c>(catalog: &'c Catalog, id: &str) -> Option<&'c Provenance> {
    match catalog.decidable(id).ok().flatten()? {
        Decidable::Pack(p) => catalog.pack(&p).map(|p| &p.provenance),
        Decidable::Rule(r) => catalog
            .rule(&r)
            .map(|r| &r.provenance)
            .or_else(|| catalog.policy(&r).map(|p| &p.provenance)),
        Decidable::Capability(c) => catalog.capability(&c).map(|c| &c.provenance),
        Decidable::Setup(s) => catalog.setup(&s).map(|s| &s.provenance),
    }
}

/// The text of an item's file: from the embedded packs, or from the repository.
fn item_file(p: &Provenance, root: Option<&std::path::Path>) -> Option<String> {
    let shown = p.file.shown();
    let bytes = match p.file.origin() {
        Origin::Bundled => FileTree::bundled()
            .get(shown.strip_prefix("packs/")?)?
            .as_bytes()
            .to_vec(),
        Origin::Project => std::fs::read(root?.join(shown)).ok()?,
    };
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// `forge explain <id>`: the item's file, then every section's entries about it (11.21). An id that names nothing
/// is `unknown id <id>`, exit 2; outside a git repository, a bundled item's file alone (11.22).
pub fn explain(
    ctx: &Context<'_>,
    target: Target,
    id: &str,
    render: Render,
) -> Result<Exit, AppError> {
    let loaded = match Loaded::load(ctx, target) {
        Err(AppError::NotInRepository) => {
            let bundled = catalog(ctx, None)?;
            let p = provenance(&bundled, id).ok_or_else(|| AppError::UnknownId(id.to_owned()))?;
            let text = item_file(p, None).unwrap_or_default();
            print_file(ctx, p, &text, None, render)?;
            return Ok(Exit::Done);
        }
        other => other?,
    };
    let p = provenance(&loaded.catalog, id).ok_or_else(|| AppError::UnknownId(id.to_owned()))?;
    let text = item_file(p, loaded.root.as_deref()).unwrap_or_default();
    let report = analyse(ctx, &loaded, READ_ONLY, |a| {
        Ok(report_of(&a, false, &crate::audit::run(&a)))
    })?
    .about(id);
    print_file(ctx, p, &text, Some(&report), render)?;
    Ok(Exit::Done)
}

fn print_file(
    ctx: &Context<'_>,
    p: &Provenance,
    text: &str,
    report: Option<&Report>,
    render: Render,
) -> Result<(), AppError> {
    let keys: Vec<SectionKey> = SectionKey::ALL
        .into_iter()
        .filter(|k| {
            !matches!(
                k,
                SectionKey::Forge | SectionKey::Counts | SectionKey::CommitCheck | SectionKey::Ci
            )
        })
        .filter(|k| report.is_some_and(|r| !r.is_empty(*k)))
        .collect();
    match render {
        Render::Text => {
            let mut out = format!("{}:\n{text}", p.file.shown());
            if !out.ends_with('\n') {
                out.push('\n');
            }
            if let Some(r) = report {
                out.push_str(&r.text(&keys));
            }
            ctx.out.print(&out)?;
        }
        Render::Json => {
            let mut obj = serde_json::Map::new();
            obj.insert(
                "file".to_owned(),
                serde_json::Value::String(p.file.shown().to_owned()),
            );
            obj.insert(
                "text".to_owned(),
                serde_json::Value::String(text.to_owned()),
            );
            if let Some(serde_json::Value::Object(m)) = report.map(|r| r.json(&keys)) {
                obj.extend(m);
            }
            ctx.out
                .print(&format!("{}\n", pretty(&serde_json::Value::Object(obj))))?;
        }
    }
    Ok(())
}

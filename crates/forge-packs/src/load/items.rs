//! Rules and policies (spec 04), capabilities and setups (spec 05): compiled, then checked against each other
//! (replaces 02.20–02.22, `keys` setup references) and linted (warnings, 02.60).

mod catalogue;
mod enforce;
mod policy;
mod rule;
mod setup;

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ids::{ActionId, CapabilityId, CatalogueId, LanguageId, PackId, RuleId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found, globs};
use crate::model::Owner;
use crate::model::items::{Capability, Catalogue, Policy, Rule, Setup, Shape};
use crate::model::support::Tool;
use crate::model::values::FilePatterns;
use crate::wire::{Kind, capability as wc, catalogue as wk, policy as wp, rule as wr, setup as ws};

/// The item files found in the layout.
pub(crate) struct Gathered {
    pub(crate) rules: Vec<Found>,
    pub(crate) policies: Vec<Found>,
    pub(crate) capabilities: Vec<Found>,
    pub(crate) catalogues: Vec<Found>,
    pub(crate) setups: Vec<Found>,
}

/// The compiled items.
#[derive(Default)]
pub(crate) struct Items {
    pub(crate) rules: BTreeMap<RuleId, Rule>,
    pub(crate) policies: BTreeMap<RuleId, Policy>,
    pub(crate) capabilities: BTreeMap<CapabilityId, Capability>,
    pub(crate) catalogues: BTreeMap<CatalogueId, Catalogue>,
    pub(crate) setups: BTreeMap<SetupId, Setup>,
}

/// What a rule's checks need from elsewhere.
struct Env<'a> {
    tools: &'a BTreeMap<ToolId, Tool>,
    grammars: BTreeMap<LanguageId, Option<String>>,
    /// Each pack's `settings` Shape, for the `{setting.<key>}` its shell commands read (04.73).
    settings: BTreeMap<PackId, Shape>,
}

/// A `keys` enforcement's setup reference, checked once setups are compiled.
struct SetupRef {
    file: FileRef,
    pointer: String,
    setup: SetupId,
    action: ActionId,
}

pub(crate) fn compile(
    found: Gathered,
    tools: &BTreeMap<ToolId, Tool>,
    grammars: BTreeMap<LanguageId, Option<String>>,
    settings: BTreeMap<PackId, Shape>,
    ctx: &mut Ctx<'_>,
) -> Items {
    ctx.names.capabilities = found.capabilities.iter().filter_map(|f| CapabilityId::parse(&f.id).ok()).collect();
    let env = Env { tools, grammars, settings };
    let (mut items, mut setup_refs, mut replaces) = (Items::default(), Vec::new(), Vec::new());
    let rules = read::<wr::RuleFile, RuleId>(found.rules, (Kind::Rule, ItemClass::Rule), (&mut replaces, ctx));
    for (id, f, (w, _)) in rules {
        items.rules.extend(rule::rule(id.clone(), (&f, w), &env, &mut setup_refs, ctx).map(|r| (id, r)));
    }
    let policies =
        read::<wp::PolicyFile, RuleId>(found.policies, (Kind::Policy, ItemClass::Rule), (&mut replaces, ctx));
    for (id, f, read) in policies {
        items.policies.extend(policy::policy(id.clone(), &f, read, ctx).map(|p| (id, p)));
    }
    policy::check_sandbox_keys(&items.policies, ctx);
    let class = (Kind::Capability, ItemClass::Capability);
    for (id, f, (w, _)) in read::<wc::CapabilityFile, CapabilityId>(found.capabilities, class, (&mut replaces, ctx)) {
        items.capabilities.extend(setup::capability(id.clone(), &f, w, ctx).map(|c| (id, c)));
    }
    let class = (Kind::Catalogue, ItemClass::Catalogue);
    for (id, f, (w, _)) in read::<wk::CatalogueFile, CatalogueId>(found.catalogues, class, (&mut replaces, ctx)) {
        items.catalogues.extend(catalogue::catalogue(id.clone(), &f, w, &env, ctx).map(|c| (id, c)));
    }
    for (id, f, (w, _)) in
        read::<ws::SetupFile, SetupId>(found.setups, (Kind::Setup, ItemClass::Setup), (&mut replaces, ctx))
    {
        items.setups.extend(setup::setup(id.clone(), (&f, w), &env, ctx).map(|s| (id, s)));
    }
    check_setup_refs(setup_refs, &items.setups, ctx);
    check_replaces(replaces, &items, ctx);
    lint(&items, ctx);
    items
}

/// An item file as read: what its `replaces` names.
trait ItemFile: DeserializeOwned {
    fn replaces(&self) -> Option<&Vec<String>>;
}

impl ItemFile for wr::RuleFile {
    fn replaces(&self) -> Option<&Vec<String>> {
        self.replaces.as_ref()
    }
}

impl ItemFile for wp::PolicyFile {
    fn replaces(&self) -> Option<&Vec<String>> {
        self.replaces.as_ref()
    }
}

impl ItemFile for wc::CapabilityFile {
    fn replaces(&self) -> Option<&Vec<String>> {
        self.replaces.as_ref()
    }
}

impl ItemFile for wk::CatalogueFile {
    fn replaces(&self) -> Option<&Vec<String>> {
        self.replaces.as_ref()
    }
}

impl ItemFile for ws::SetupFile {
    fn replaces(&self) -> Option<&Vec<String>> {
        self.replaces.as_ref()
    }
}

/// An item file's `replaces`, checked once every item is compiled: its file, owner, class and targets.
type Replaces = (FileRef, Owner, ItemClass, Vec<String>);

/// The files of one kind that read and whose id parses, each with its JSON, its `replaces` noted.
fn read<W: ItemFile, I: std::str::FromStr>(
    found: Vec<Found>,
    (kind, class): (Kind, ItemClass),
    (replaces, ctx): (&mut Vec<Replaces>, &mut Ctx<'_>),
) -> Vec<(I, Found, (W, Value))> {
    let mut out = Vec::new();
    for f in found {
        let Some((w, written)) =
            ctx.reader.read_raw::<W>(kind, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let Ok(id) = f.id.parse::<I>() else { continue };
        replaces.push((f.file.file.clone(), f.owner.clone(), class, w.replaces().cloned().unwrap_or_default()));
        out.push((id, f, (w, written)));
    }
    out
}

/// The setups and actions `keys` enforcements name exist (02.54).
fn check_setup_refs(refs: Vec<SetupRef>, setups: &BTreeMap<SetupId, Setup>, ctx: &mut Ctx<'_>) {
    for r in refs {
        match setups.get(&r.setup) {
            None => {
                ctx.issues.error(&r.file, ptr(&r.pointer, "setup"), format!("no setup {} is loaded (02.54)", r.setup))
            }
            Some(s) if !s.actions.iter().any(|a| a.id.as_ref() == Some(&r.action)) => {
                ctx.issues.error(
                    &r.file,
                    ptr(&r.pointer, "action"),
                    format!("the setup {} has no action {}", r.setup, r.action),
                );
            }
            Some(_) => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemClass {
    Rule,
    Capability,
    Catalogue,
    Setup,
}

/// 02.20–02.22.
fn check_replaces(list: Vec<Replaces>, items: &Items, ctx: &mut Ctx<'_>) {
    for (file, owner, class, targets) in list {
        for (i, t) in targets.iter().enumerate() {
            let pointer = ptr("/replaces", i);
            let target_owner = match class {
                ItemClass::Rule => RuleId::parse(t).ok().and_then(|id| {
                    items
                        .rules
                        .get(&id)
                        .map(|r| r.provenance.owner.clone())
                        .or_else(|| items.policies.get(&id).map(|p| p.provenance.owner.clone()))
                }),
                ItemClass::Capability => CapabilityId::parse(t)
                    .ok()
                    .and_then(|id| items.capabilities.get(&id).map(|c| c.provenance.owner.clone())),
                ItemClass::Catalogue => CatalogueId::parse(t)
                    .ok()
                    .and_then(|id| items.catalogues.get(&id).map(|c| c.provenance.owner.clone())),
                ItemClass::Setup => {
                    SetupId::parse(t).ok().and_then(|id| items.setups.get(&id).map(|s| s.provenance.owner.clone()))
                }
            };
            let Some(target_owner) = target_owner else {
                ctx.issues.error(&file, pointer, format!("{t} names no loaded item of this kind (02.22)"));
                continue;
            };
            if let (Owner::Pack(p), Owner::Pack(q)) = (&owner, &target_owner)
                && !ctx.composes.get(p).is_some_and(|s| s.contains(q))
            {
                ctx.issues.error(&file, pointer, format!("{t} is of {q}, which {p} does not compose (02.21)"));
            }
        }
    }
}

/// Warnings (02.60): `Advice`-prefixed descriptions (04.17), duplicate
/// `relevant` statements (05.65). A rule without tests is a load issue (04.82).
fn lint(items: &Items, ctx: &mut Ctx<'_>) {
    for r in items.rules.values() {
        if r.description.starts_with("Advice") {
            ctx.issues.warn(
                &r.provenance.file,
                "/description",
                "a description starting with Advice reads twice in a finding (04.17)",
            );
        }
    }
    let mut relevant: BTreeMap<&str, &CapabilityId> = BTreeMap::new();
    for c in items.capabilities.values() {
        for (i, text) in c.offer.relevant.iter().enumerate() {
            if let Some(other) = relevant.insert(text.as_str(), &c.offer.id) {
                ctx.issues.warn(
                    &c.provenance.file,
                    ptr("/relevant", i),
                    format!("{other} has the same relevant statement (05.65)"),
                );
            }
        }
    }
}

fn patterns(list: Option<&Vec<String>>, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> FilePatterns {
    match globs::patterns(list.map(Vec::as_slice).unwrap_or_default(), &ctx.names.roles) {
        Ok(p) => p,
        Err(e) => {
            ctx.issues.error(file, pointer, e);
            FilePatterns::default()
        }
    }
}

/// The item being compiled: its owner, its file, and what it may reference.
struct Here<'a> {
    owner: &'a Owner,
    file: &'a FileRef,
    env: &'a Env<'a>,
}

/// The key of a data `files_via` names that holds its mapping rules (04.129).
pub(crate) const RELATED_KEY: &str = "related";

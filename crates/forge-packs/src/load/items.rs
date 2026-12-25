//! Rules and policies (spec 04), capabilities and setups (spec 05): compiled, then checked against each other
//! (replaces 02.20–02.22, `keys` setup references) and linted (warnings, 02.60).

mod action;
mod catalogue;
mod compile;
mod enforce;
mod files;
mod grep;
mod keys;
mod policy;
mod rule;
mod setup;

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ids::{ActionId, CapabilityId, CatalogueId, LanguageId, PackId, RuleId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found, globs};
use crate::model::items::{Capability, Catalogue, Policy, Rule, Setup, Shape};
use crate::model::support::Tool;
use crate::model::values::FilePatterns;
use crate::model::{Owner, Provenance};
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

impl Items {
    /// Where the item `id` of `kind` is from; rules and policies count as one kind (02.22).
    fn provenance(&self, kind: Kind, id: &str) -> Option<&Provenance> {
        match kind {
            Kind::Rule | Kind::Policy => {
                let id = RuleId::parse(id).ok()?;
                let policy = || self.policies.get(&id).map(|p| &p.provenance);
                self.rules.get(&id).map(|r| &r.provenance).or_else(policy)
            }
            Kind::Capability => self.capabilities.get(&CapabilityId::parse(id).ok()?).map(|c| &c.provenance),
            Kind::Catalogue => self.catalogues.get(&CatalogueId::parse(id).ok()?).map(|c| &c.provenance),
            Kind::Setup => self.setups.get(&SetupId::parse(id).ok()?).map(|s| &s.provenance),
            _ => None,
        }
    }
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
    let rules = read::<wr::RuleFile, RuleId>(found.rules, Kind::Rule, (&mut replaces, ctx));
    for (id, f, (w, written)) in rules {
        reads_twice(&written, &f.file.file, ctx);
        items.rules.extend(rule::rule(id.clone(), (&f, w), &env, &mut setup_refs, ctx).map(|r| (id, r)));
    }
    let policies = read::<wp::PolicyFile, RuleId>(found.policies, Kind::Policy, (&mut replaces, ctx));
    for (id, f, read) in policies {
        items.policies.extend(policy::policy(id.clone(), &f, read, ctx).map(|p| (id, p)));
    }
    policy::check_sandbox_keys(&items.policies, ctx);
    let class = Kind::Capability;
    for (id, f, (w, _)) in read::<wc::CapabilityFile, CapabilityId>(found.capabilities, class, (&mut replaces, ctx)) {
        items.capabilities.extend(setup::capability(id.clone(), &f, w, ctx).map(|c| (id, c)));
    }
    let class = Kind::Catalogue;
    for (id, f, (w, _)) in read::<wk::CatalogueFile, CatalogueId>(found.catalogues, class, (&mut replaces, ctx)) {
        items.catalogues.extend(catalogue::catalogue(id.clone(), &f, w, &env, ctx).map(|c| (id, c)));
    }
    for (id, f, (w, _)) in read::<ws::SetupFile, SetupId>(found.setups, Kind::Setup, (&mut replaces, ctx)) {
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

/// An item file's `replaces`, checked once every item is compiled: its file, owner, kind and targets.
type Replaces = (FileRef, Owner, Kind, Vec<String>);

/// The files of one kind that read and whose id parses, each with its JSON, its `replaces` noted.
fn read<W: ItemFile, I: std::str::FromStr>(
    found: Vec<Found>,
    kind: Kind,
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
        replaces.push((f.file.file.clone(), f.owner.clone(), kind, w.replaces().cloned().unwrap_or_default()));
        out.push((id, f, (w, written)));
    }
    out
}

/// The setups and actions `keys` enforcements name exist (02.54), and the action sets values (04.54).
fn check_setup_refs(refs: Vec<SetupRef>, setups: &BTreeMap<SetupId, Setup>, ctx: &mut Ctx<'_>) {
    for r in refs {
        let Some(setup) = setups.get(&r.setup) else {
            ctx.issues.error(&r.file, ptr(&r.pointer, "setup"), format!("no setup {} is loaded (02.54)", r.setup));
            continue;
        };
        let why = match setup.action(&r.action) {
            None => format!("the setup {} has no action {}", r.setup, r.action),
            Some(a) if a.step.set().is_none() => {
                format!("the action {} of {} sets no value: only a `set` gives {{setup}} (04.54)", r.action, r.setup)
            }
            Some(_) => continue,
        };
        ctx.issues.error(&r.file, ptr(&r.pointer, "action"), why);
    }
}

/// 02.20–02.22.
fn check_replaces(list: Vec<Replaces>, items: &Items, ctx: &mut Ctx<'_>) {
    for (file, owner, kind, targets) in list {
        for (i, t) in targets.iter().enumerate() {
            let pointer = ptr("/replaces", i);
            let Some(target) = items.provenance(kind, t) else {
                ctx.issues.error(&file, pointer, format!("{t} names no loaded item of this kind (02.22)"));
                continue;
            };
            if let (Owner::Pack(p), Owner::Pack(q)) = (&owner, &target.owner)
                && !ctx.composes(p, q)
            {
                ctx.issues.error(&file, pointer, format!("{t} is of {q}, which {p} does not compose (02.21)"));
            }
        }
    }
}

/// The fields of an enforcement that hold a finding's message, or one per kind of finding.
const MESSAGES: [&str; 2] = ["says", "unmatched"];

/// The messages of the enforcements `written`, each with where it is.
fn messages<'v>(written: &'v Value, at: String, out: &mut Vec<(String, &'v str)>) {
    match written {
        Value::Array(items) => items.iter().enumerate().for_each(|(i, v)| messages(v, ptr(&at, i), out)),
        Value::Object(fields) => {
            for (name, v) in fields {
                let at = ptr(&at, name);
                match v {
                    Value::String(text) if MESSAGES.contains(&name.as_str()) => out.push((at, text)),
                    Value::Object(kinds) if MESSAGES.contains(&name.as_str()) => {
                        out.extend(kinds.iter().filter_map(|(k, text)| Some((ptr(&at, k), text.as_str()?))));
                    }
                    _ => messages(v, at, out),
                }
            }
        }
        _ => {}
    }
}

/// 04.17: a warning per text of the rule `written` that starts with `Advice`, which an advice finding says before it.
fn reads_twice(written: &Value, file: &FileRef, ctx: &mut Ctx<'_>) {
    let mut texts = Vec::new();
    texts.extend(written["description"].as_str().map(|d| ("/description".to_owned(), d)));
    messages(&written["enforce"], "/enforce".into(), &mut texts);
    for (at, _) in texts.into_iter().filter(|(_, text)| text.starts_with("Advice")) {
        ctx.issues.warn(file, at, "a text starting with Advice reads twice in a finding (04.17)");
    }
}

/// Warnings (02.60): duplicate `relevant` statements (05.65). A rule without tests is a load issue (04.82).
fn lint(items: &Items, ctx: &mut Ctx<'_>) {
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
            ctx.issues.error(file, ptr(&pointer, e.index), e.why);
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

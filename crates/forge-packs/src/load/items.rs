//! Rules and policies (spec 04), capabilities and setups (spec 05): compiled, then checked against each other
//! (replaces 02.20–02.22, `keys` setup references) and linted (warnings, 02.60).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use forge_core::version::VersionRange;
use serde_json::{Map, Value};

use crate::ids::{ActionId, CapabilityId, EcosystemId, LanguageId, OpName, PackId, RuleId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::cond::{self, At};
use crate::load::{Ctx, Found, FoundSetup, globs};
use crate::model::code::kind;
use crate::model::condition::{AtomKind, Site};
use crate::model::items::{
    Action, AstGrep, BaseRef, Behaviour, Capability, Decider, DeciderRef, Decision, Deliver, Enforcement,
    EngineFunction, FilesCheck, FilesForm, FilesVia, Fix, Grep, Guard, GuardMatch, Hint, KeyAssert, KeyCheck, KeyOp,
    Keys, Level, Need, Os, OsNote, Pack, PackageSpec, PatternMode, Permission, Phase, Policy, PolicyBody, PolicyCase,
    PolicyTests, Presence, Rule, RuleCase, RuleTests, RunCheck, SandboxEntry, SandboxValue, Scope, ScopeFiles, Scratch,
    Setup, SetupAction, SetupStep, Severity, StandIn, TestDep, ToolCheck, TypeTest, Via,
};
use crate::model::support::{Placed, Tool};
use crate::model::values::{FilePattern, FilePatterns, Pattern, Polarity, Template};
use crate::model::{Owner, Section};
use crate::wire::{Kind, capability as wc, policy as wp, rule as wr, setup as ws};

/// The item files found in the layout.
pub(crate) struct Gathered {
    pub(crate) rules: Vec<Found>,
    pub(crate) policies: Vec<Found>,
    pub(crate) capabilities: Vec<Found>,
    pub(crate) setups: Vec<FoundSetup>,
}

/// The compiled items.
#[derive(Default)]
pub(crate) struct Items {
    pub(crate) rules: BTreeMap<RuleId, Rule>,
    pub(crate) policies: BTreeMap<RuleId, Policy>,
    pub(crate) capabilities: BTreeMap<CapabilityId, Capability>,
    pub(crate) setups: BTreeMap<SetupId, Setup>,
}

/// What a rule's checks need from elsewhere.
struct Env<'a> {
    capabilities: BTreeSet<String>,
    tools: &'a BTreeMap<ToolId, Tool>,
    packs: &'a BTreeMap<PackId, Pack>,
    grammars: BTreeMap<LanguageId, Option<String>>,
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
    packs: &BTreeMap<PackId, Pack>,
    grammars: BTreeMap<LanguageId, Option<String>>,
    ctx: &mut Ctx<'_>,
) -> Items {
    let capabilities = found.capabilities.iter().map(|f| f.id.clone()).collect();
    let env = Env { capabilities, tools, packs, grammars };
    let mut items = Items::default();
    let mut setup_refs = Vec::new();
    let mut replaces: Vec<(FileRef, Owner, String, ItemClass, Vec<String>)> = Vec::new();
    for f in found.rules {
        let Some((w, raw)) =
            ctx.reader.read_raw::<wr::RuleFile>(Kind::Rule, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let Ok(id) = RuleId::parse(&f.id) else {
            continue;
        };
        replaces.push((
            f.file.file.clone(),
            f.owner.clone(),
            f.id.clone(),
            ItemClass::Rule,
            w.replaces.clone().unwrap_or_default(),
        ));
        if let Some(rule) = rule(id.clone(), (&f, w, &raw), &env, &mut setup_refs, ctx) {
            items.rules.insert(id, rule);
        }
    }
    for f in found.policies {
        let Some((w, raw)) = ctx.reader.read_raw::<wp::PolicyFile>(
            Kind::Policy,
            &f.file.file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        let Ok(id) = RuleId::parse(&f.id) else {
            continue;
        };
        replaces.push((
            f.file.file.clone(),
            f.owner.clone(),
            f.id.clone(),
            ItemClass::Rule,
            w.replaces.clone().unwrap_or_default(),
        ));
        if let Some(p) = policy(id.clone(), &f, w, &raw, ctx) {
            items.policies.insert(id, p);
        }
    }
    check_sandbox_keys(&items.policies, packs, ctx);
    for f in found.capabilities {
        let Some(w) = ctx.reader.read::<wc::CapabilityFile>(
            Kind::Capability,
            &f.file.file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        let Ok(id) = CapabilityId::parse(&f.id) else {
            continue;
        };
        replaces.push((
            f.file.file.clone(),
            f.owner.clone(),
            f.id.clone(),
            ItemClass::Capability,
            w.replaces.clone().unwrap_or_default(),
        ));
        if let Some(c) = capability(id.clone(), &f, w, &env, ctx) {
            items.capabilities.insert(id, c);
        }
    }
    for f in found.setups {
        let file = f.found.file.file.clone();
        let Some((w, raw)) =
            ctx.reader.read_raw::<ws::SetupFile>(Kind::Setup, &file, f.found.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let Ok(id) = SetupId::parse(&f.found.id) else {
            continue;
        };
        replaces.push((
            file.clone(),
            f.found.owner.clone(),
            f.found.id.clone(),
            ItemClass::Setup,
            w.replaces.clone().unwrap_or_default(),
        ));
        if let Some(s) = setup(id.clone(), (&f, w, &raw), &env, ctx) {
            items.setups.insert(id, s);
        }
    }
    for r in setup_refs {
        match items.setups.get(&r.setup) {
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
    check_replaces(replaces, &items, ctx);
    lint(&items, ctx);
    items
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemClass {
    Rule,
    Capability,
    Setup,
}

/// 02.20–02.22.
fn check_replaces(list: Vec<(FileRef, Owner, String, ItemClass, Vec<String>)>, items: &Items, ctx: &mut Ctx<'_>) {
    for (file, owner, _, class, targets) in list {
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

/// Warnings (02.60): capabilities without tests (02.60), `Advice`-prefixed descriptions (04.17), duplicate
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
        if c.selected.is_empty() && c.not_selected.is_empty() {
            ctx.issues.warn(&c.provenance.file, "", "the capability has no tests (02.60)");
        }
        for (i, text) in c.relevant.iter().enumerate() {
            if let Some(other) = relevant.insert(text.as_str(), &c.id) {
                ctx.issues.warn(
                    &c.provenance.file,
                    ptr("/relevant", i),
                    format!("{other} has the same relevant statement (05.65)"),
                );
            }
        }
    }
}

fn template(text: &str) -> Template {
    Template::new(text)
}

fn section(raw: &Value, pointer: &str) -> Section {
    Section::new(raw.pointer(pointer).cloned().unwrap_or(Value::Null))
}

fn patterns(list: Option<&Vec<String>>, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> FilePatterns {
    match globs::patterns(list.map(Vec::as_slice).unwrap_or_default(), &ctx.role_names) {
        Ok(p) => p,
        Err(e) => {
            ctx.issues.error(file, pointer, e);
            FilePatterns::default()
        }
    }
}

fn mode(m: Option<wr::Mode>) -> PatternMode {
    match m {
        None | Some(wr::Mode::Forbid) => PatternMode::Forbid,
        Some(wr::Mode::NoIncrease) => PatternMode::NoIncrease,
        Some(wr::Mode::NoDecrease) => PatternMode::NoDecrease,
    }
}

fn phase(p: wr::Phase) -> Phase {
    match p {
        wr::Phase::Format => Phase::Format,
        wr::Phase::Lint => Phase::Lint,
        wr::Phase::Codegen => Phase::Codegen,
        wr::Phase::Typecheck => Phase::Typecheck,
        wr::Phase::Migration => Phase::Migration,
        wr::Phase::Test => Phase::Test,
    }
}

fn base(b: Option<wr::Base>) -> BaseRef {
    match b {
        Some(wr::Base::Branch) => BaseRef::Branch,
        _ => BaseRef::Change,
    }
}

fn stand_in(s: Option<crate::wire::True>) -> StandIn {
    if s.is_some() { StandIn::Allowed } else { StandIn::Refused }
}

fn ecosystem(s: &str, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<EcosystemId> {
    let at = At { file, pointer, site: Site::Rule, default_file: None };
    cond::ecosystem(s, &at, &ctx.names, &mut ctx.issues)
}

/// The item being compiled: its owner, its file, and what it may reference.
struct Here<'a> {
    owner: &'a Owner,
    file: &'a FileRef,
    env: &'a Env<'a>,
}

fn action(a: &wr::Action, here: &Here<'_>, pointer: String, ctx: &mut Ctx<'_>) -> Option<Action> {
    let (owner, file, env) = (here.owner, here.file, here.env);
    match a {
        wr::Action::Tool(t) => {
            let tool = ctx.tool(&t.tool, file, ptr(&pointer, "tool"))?;
            op(&tool, (&t.op, t.args.as_ref().map_or(0, Vec::len)), here, ptr(&pointer, "op"), ctx)
                .map(|op| Action::Tool { tool, op, args: t.args.clone().unwrap_or_default() })
        }
        wr::Action::Function(f) => match EngineFunction::ALL.into_iter().find(|e| e.as_str() == f.function) {
            Some(function) => Some(Action::Function { function, with: f.with.clone().unwrap_or_default() }),
            None => {
                ctx.issues.error(file, ptr(&pointer, "function"), format!("no engine function {}", f.function));
                None
            }
        },
        wr::Action::Extension(x) => {
            let code = ctx.code_ref::<kind::Check>(&x.extension, owner, file, ptr(&pointer, "extension"))?;
            Some(Action::Extension { code, with: x.with.clone().unwrap_or_default() })
        }
        wr::Action::Shell(s) => {
            let mut tools = Vec::new();
            for (i, t) in s.tools.iter().flatten().enumerate() {
                tools.push(ctx.tool(t, file, ptr(&ptr(&pointer, "tools"), i))?);
            }
            let read = match &s.read {
                Some(r) => {
                    let Some((t, reader)) = r.split_once('.') else {
                        ctx.issues.error(file, ptr(&pointer, "read"), "read names <tool>.<reader>");
                        return None;
                    };
                    let tool = ctx.tool(t, file, ptr(&pointer, "read"))?;
                    if !env.tools.get(&tool).is_some_and(|x| x.readers.contains_key(reader)) {
                        ctx.issues.error(
                            file,
                            ptr(&pointer, "read"),
                            format!("the tool {tool} has no reader {reader}"),
                        );
                        return None;
                    }
                    Some((tool, reader.to_owned()))
                }
                None => None,
            };
            Some(Action::Shell { script: s.shell.clone(), tools, read })
        }
    }
}

/// An operation of a tool, declared, taking `args` arguments.
fn op(
    tool: &ToolId,
    (name, args): (&str, usize),
    here: &Here<'_>,
    pointer: String,
    ctx: &mut Ctx<'_>,
) -> Option<OpName> {
    let (file, env) = (here.file, here.env);
    let n = OpName::parse(name).map_err(|e| ctx.issues.error(file, pointer.clone(), e.to_string())).ok()?;
    // A tool whose own file has issues is reported there; its operations are not judged twice.
    let Some(t) = env.tools.get(tool) else {
        return Some(n);
    };
    let Some(decl) = t.operations.get(&n) else {
        ctx.issues.error(file, pointer, format!("invalid rule: {tool} has no operation {n}"));
        return None;
    };
    let params = usize::try_from(decl.params).unwrap_or(usize::MAX);
    let fits = args == params || (args > params && decl.rest == crate::model::support::Rest::Allowed);
    if !fits {
        ctx.issues.error(file, pointer, format!("{tool} {n} takes {params} argument(s), {args} given"));
    }
    Some(n)
}

fn where_test(w: &wr::Where, raw: Option<&Value>) -> TypeTest {
    let inner = |key: &str| Section::new(raw.and_then(|r| r.get(key)).cloned().unwrap_or(Value::Null));
    match w {
        wr::Where::Type(_) => TypeTest::Type(inner("type")),
        wr::Where::Declared(_) => TypeTest::Declared(inner("declared")),
        wr::Where::Deprecated(_) => TypeTest::Deprecated,
        wr::Where::Not(n) => TypeTest::Not(Box::new(where_test(n, raw.and_then(|r| r.get("not"))))),
    }
}

#[allow(clippy::too_many_lines)]
fn rule(
    id: RuleId,
    (f, w, raw): (&Found, wr::RuleFile, &Value),
    env: &Env<'_>,
    setup_refs: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Rule> {
    let file = f.file.file.clone();
    let file = &file;
    let owner = &f.owner;
    let here = Here { owner, file, env };
    let scope = {
        let s = w.scope.as_ref();
        let language = s.and_then(|s| s.language.as_deref()).and_then(|l| match LanguageId::parse(l) {
            Ok(l) if ctx.names.languages.contains(&l) => Some(l),
            Ok(l) => {
                ctx.issues.error(file, "/scope/language", format!("no language {l} is declared (02.54)"));
                None
            }
            Err(e) => {
                ctx.issues.error(file, "/scope/language", e.to_string());
                None
            }
        });
        let files = match s.and_then(|s| s.files.as_ref()) {
            Some(list) => ScopeFiles::Matching(patterns(Some(list), file, "/scope/files".into(), ctx)),
            None => ScopeFiles::All,
        };
        let scratch = if s.and_then(|s| s.scratch).is_some() { Scratch::Included } else { Scratch::Repository };
        Scope { language, files, scratch }
    };
    let at = At { file, pointer: "/when".into(), site: Site::Rule, default_file: None };
    let when = cond::run(w.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
    super::checks::rule(&w, &super::checks::Subject { file, tools: env.tools, when: &when }, ctx);
    let mut enforce = Vec::new();
    for (i, e) in w.enforce.iter().enumerate() {
        let p = ptr("/enforce", i);
        let compiled = match e {
            wr::Enforcement::AstGrep(a) => {
                let p = ptr(&p, "ast-grep");
                let grammar = scope.language.as_ref().and_then(|l| env.grammars.get(l).cloned().flatten());
                let mut rule_obj = Map::new();
                rule_obj.insert("rule".into(), Value::Object(a.rule.clone()));
                if let Some(c) = &a.constraints {
                    rule_obj.insert("constraints".into(), Value::Object(c.clone()));
                }
                if let Some(u) = &a.utils {
                    rule_obj.insert("utils".into(), Value::Object(u.clone()));
                }
                match &grammar {
                    Some(g) => {
                        if let Err(m) = ctx.inventory.check_ast_grep(g, &Value::Object(rule_obj.clone())) {
                            ctx.issues.error(
                                file,
                                ptr(&p, "rule"),
                                format!("the ast-grep rule does not compile: {m} (04.22)"),
                            );
                        }
                    }
                    None => {
                        ctx.issues.error(file, p.clone(), "an ast-grep enforcement needs scope.language with a grammar")
                    }
                }
                let raw_where = raw.pointer(&ptr(&p, "where"));
                let where_ = a
                    .where_
                    .iter()
                    .flatten()
                    .map(|(var, t)| (var.clone(), where_test(t, raw_where.and_then(|r| r.get(var)))))
                    .collect();
                let mut needs = Vec::new();
                for (j, n) in a.needs.iter().flatten().enumerate() {
                    if let Some(e) = ecosystem(&n.ecosystem, file, format!("{p}/needs/{j}/ecosystem"), ctx) {
                        needs.push(Need { ecosystem: e, name: n.name.clone() });
                    }
                }
                Some(Enforcement::AstGrep(AstGrep {
                    mode: mode(a.mode),
                    rule: rule_obj,
                    where_,
                    needs,
                    stand_in: stand_in(a.stand_in),
                }))
            }
            wr::Enforcement::Grep(g) => {
                let p = ptr(&p, "grep");
                let table = g.table.as_deref().and_then(|t| ctx.data_name(t, file, ptr(&p, "table")));
                // `records` reads its record syntax from the data of that name.
                if let Some(r) = &g.records {
                    ctx.data_name(r, file, ptr(&p, "records"));
                }
                let mut list: Vec<(String, &str)> = Vec::new();
                if let Some(pt) = &g.pattern {
                    list.push((ptr(&p, "pattern"), pt));
                }
                for (j, gp) in g.patterns.iter().flatten().enumerate() {
                    list.push((format!("{p}/patterns/{j}/pattern"), &gp.pattern));
                }
                if list.is_empty() && table.is_none() && g.records.is_none() {
                    ctx.issues.error(file, p.clone(), "a grep enforcement gives pattern, patterns, table or records");
                }
                let mut compiled = Vec::new();
                for (pp, text) in list {
                    // A table's patterns hold placeholders filled per entry; they compile once rendered.
                    if table.is_some() && !crate::model::values::placeholders(text).is_empty() {
                        continue;
                    }
                    match Pattern::new(text) {
                        Ok(pat) => compiled.push(pat),
                        Err(m) => ctx.issues.error(file, pp, m),
                    }
                }
                Some(Enforcement::Grep(Grep {
                    mode: mode(g.mode),
                    patterns: compiled,
                    table,
                    options: section(raw, &p),
                    stand_in: stand_in(g.stand_in),
                }))
            }
            wr::Enforcement::Tool(t) => {
                let p = ptr(&p, "tool");
                ctx.tool(&t.tool, file, ptr(&p, "tool")).and_then(|tool| {
                    let spec = env.tools.get(&tool);
                    if spec.is_some_and(|x| x.audit.is_none()) {
                        ctx.issues.error(file, ptr(&p, "tool"), format!("the tool {tool} has no audit"));
                        return None;
                    }
                    let codes = t.codes.clone().unwrap_or_default();
                    if codes.is_empty() && t.settings.as_ref().is_none_or(Map::is_empty) {
                        ctx.issues.error(file, p.clone(), "a tool enforcement switches codes on, gives settings, or both (04.43)");
                    }
                    let places = spec.map(|x| x.code_places);
                    if !codes.is_empty() && places.is_some_and(|c| c.codes == Placed::Undeclared) {
                        ctx.issues.error(
                            file,
                            ptr(&p, "codes"),
                            format!("the tool {tool} declares no place for codes (audit.effective.at), so a rule cannot switch its codes on (06.145)"),
                        );
                    }
                    for code in t.options.iter().flat_map(|o| o.keys()) {
                        if !codes.contains(code) {
                            ctx.issues.error(file, ptr(&ptr(&p, "options"), code), format!("{code} is not one of the enforcement's codes (04.127)"));
                        }
                    }
                    if t.options.as_ref().is_some_and(|o| !o.is_empty()) && places.is_some_and(|c| c.options == Placed::Undeclared) {
                        ctx.issues.error(
                            file,
                            ptr(&p, "options"),
                            format!("the tool {tool} declares no place for a code's options (config.options_at) (06.146)"),
                        );
                    }
                    Some(Enforcement::Tool(ToolCheck {
                        tool,
                        codes,
                        settings: t.settings.clone().unwrap_or_default(),
                        options: t.options.clone().unwrap_or_default(),
                    }))
                })
            }
            wr::Enforcement::Keys(k) => {
                let p = ptr(&p, "keys");
                let config = k.config.as_deref().and_then(|t| ctx.tool(t, file, ptr(&p, "config")));
                if let Some(s) = &k.setup {
                    let setup = SetupId::parse(&s.setup);
                    let action = ActionId::parse(&s.action);
                    match (setup, action) {
                        (Ok(setup), Ok(action)) => {
                            setup_refs.push(SetupRef { file: file.clone(), pointer: ptr(&p, "setup"), setup, action })
                        }
                        _ => ctx.issues.error(file, ptr(&p, "setup"), "setup names a setup id and an action id"),
                    }
                }
                let mut asserts = Vec::new();
                for (j, a) in k.assert.iter().enumerate() {
                    let ap = format!("{p}/assert/{j}");
                    let check = match (a.op, a.present) {
                        (Some(op), None) => KeyCheck::Op(key_op(op)),
                        (None, Some(wr::Presence::Required)) => KeyCheck::Present(Presence::Required),
                        (None, Some(wr::Presence::Forbidden)) => KeyCheck::Present(Presence::Forbidden),
                        _ => {
                            ctx.issues.error(file, ap, "an assertion gives op or present, one of them");
                            continue;
                        }
                    };
                    for (field, text) in
                        [("pattern", &a.pattern), ("matching", &a.matching), ("values_matching", &a.values_matching)]
                    {
                        if let Some(t) = text
                            && let Err(m) = Pattern::new(t)
                        {
                            ctx.issues.error(file, ptr(&ap, field), m);
                        }
                    }
                    if let Some(v) = &a.version
                        && let Err(e) = VersionRange::parse(v)
                    {
                        ctx.issues.error(
                            file,
                            ptr(&ap, "version"),
                            format!("the version range {v:?} does not parse: {e}"),
                        );
                    }
                    asserts.push(KeyAssert {
                        keys: a.key.clone().into_vec(),
                        check,
                        says: template(&a.says),
                        params: section(raw, &ap),
                    });
                }
                let mut files = Map::new();
                for key in ["files", "config", "pick", "absent"] {
                    if let Some(v) = raw.pointer(&ptr(&p, key)) {
                        files.insert(key.to_owned(), v.clone());
                    }
                }
                Some(Enforcement::Keys(Keys {
                    files: Section::new(Value::Object(files)),
                    config,
                    setup: k
                        .setup
                        .as_ref()
                        .and_then(|s| Some((SetupId::parse(&s.setup).ok()?, ActionId::parse(&s.action).ok()?))),
                    asserts,
                }))
            }
            wr::Enforcement::Files(fl) => {
                let p = ptr(&p, "files");
                let forms = [
                    (fl.pair.is_some(), FilesForm::Pair),
                    (fl.immutable.is_some(), FilesForm::Immutable),
                    (fl.forbidden.is_some(), FilesForm::Forbidden),
                    (fl.related.is_some(), FilesForm::Related),
                ];
                let chosen: Vec<FilesForm> = forms.into_iter().filter_map(|(on, f)| on.then_some(f)).collect();
                match chosen.as_slice() {
                    [form] => {
                        if let Some(c) = &fl.content
                            && let Err(m) = Pattern::new(&c.pattern)
                        {
                            ctx.issues.error(file, format!("{p}/content/pattern"), m);
                        }
                        let _ = patterns(fl.matching.as_ref(), file, ptr(&p, "matching"), ctx);
                        Some(Enforcement::Files(FilesCheck {
                            form: *form,
                            phase: Some(fl.phase.map_or(Phase::Lint, phase)),
                            base: base(fl.base),
                            says: template(&fl.says),
                            spec: section(raw, &p),
                        }))
                    }
                    _ => {
                        ctx.issues.error(
                            file,
                            p,
                            "a files enforcement gives exactly one of pair, immutable, forbidden, related",
                        );
                        None
                    }
                }
            }
            wr::Enforcement::Run(r) => {
                let p = ptr(&p, "run");
                let whole = action(&r.whole, &here, ptr(&p, "whole"), ctx);
                let files = r.files.as_ref().and_then(|a| action(a, &here, ptr(&p, "files"), ctx));
                let format_stdin = r.format_stdin.as_ref().and_then(|a| action(a, &here, ptr(&p, "format_stdin"), ctx));
                let when_changed = patterns(r.when_changed.as_ref(), file, ptr(&p, "when_changed"), ctx);
                let config_files = patterns(r.config_files.as_ref(), file, ptr(&p, "config_files"), ctx);
                let at = At { file, pointer: ptr(&p, "when"), site: Site::Enforcement, default_file: None };
                let when = cond::run(r.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
                let files_via = match &r.files_via {
                    None => FilesVia::Changed,
                    Some(wr::FilesVia::Data(d)) => {
                        let at = ptr(&ptr(&p, "files_via"), "data");
                        match ctx.data_entry(&format!("{}.{RELATED_KEY}", d.data), file, at) {
                            Some((name, _)) => {
                                ctx.related_data.insert(name.clone());
                                FilesVia::Data(name)
                            }
                            None => FilesVia::Changed,
                        }
                    }
                    Some(wr::FilesVia::Tool(_)) => {
                        if !matches!(whole, Some(Action::Tool { .. })) {
                            ctx.issues.error(
                                file,
                                ptr(&p, "files_via"),
                                "files_via: tool needs a tool operation (resolution 68)",
                            );
                        }
                        FilesVia::Tool
                    }
                };
                whole.map(|whole| {
                    Enforcement::Run(Box::new(RunCheck {
                        phase: phase(r.phase),
                        whole,
                        files,
                        format_stdin,
                        when_changed,
                        config_files,
                        timeout: Duration::from_secs(u64::from(r.timeout.unwrap_or(DEFAULT_TIMEOUT_SECS))),
                        base: base(r.base),
                        when,
                        files_via,
                        options: section(raw, &p),
                    }))
                })
            }
        };
        if let Some(c) = compiled {
            enforce.push(c);
        }
    }
    // 04.42: a stand-in stands in for the rule's `tool` enforcements; a rule without one has nothing to stand in for.
    if !w.enforce.iter().any(|e| matches!(e, wr::Enforcement::Tool(_))) {
        for (i, e) in w.enforce.iter().enumerate() {
            let standing = match e {
                wr::Enforcement::AstGrep(a) => a.stand_in.is_some(),
                wr::Enforcement::Grep(g) => g.stand_in.is_some(),
                _ => false,
            };
            if standing {
                ctx.issues.error(
                    file,
                    ptr("/enforce", i),
                    "stand_in needs a tool enforcement in the same rule (04.42)",
                );
            }
        }
    }
    let fix = w.fix.as_ref().and_then(|fx| {
        let apply = action(&fx.apply, &here, "/fix/apply".into(), ctx)?;
        let check = fx.check.as_ref().and_then(|a| action(a, &here, "/fix/check".into(), ctx));
        let _ = patterns(fx.when_changed.as_ref(), file, "/fix/when_changed".into(), ctx);
        Some(Fix { apply, check, options: section(raw, "/fix") })
    });
    let hint = match (w.hint.clone(), w.accept_hint.is_some()) {
        (None, false) => Hint::None,
        (Some(t), false) => Hint::Text(t),
        (None, true) => Hint::Accept,
        (Some(_), true) => {
            ctx.issues.error(
                file,
                "/accept_hint".to_owned(),
                "a rule gives either hint or accept_hint, not both (04.19)",
            );
            Hint::Accept
        }
    };
    let mut replaces = Vec::new();
    for r in w.replaces.iter().flatten() {
        if let Ok(r) = RuleId::parse(r) {
            replaces.push(r);
        }
    }
    let tests = w.tests.as_ref().map(|t| rule_tests(t, &scope, file, ctx)).unwrap_or_default();
    Some(Rule {
        id,
        provenance: f.provenance(),
        description: w.description,
        scope,
        when,
        unmet: w.unmet,
        severity: match w.severity {
            None | Some(wr::Severity::Error) => Severity::Error,
            Some(wr::Severity::Advice) => Severity::Advice,
            Some(wr::Severity::AdviceInTurn) => Severity::AdviceInTurn,
        },
        enforce,
        fix,
        hint,
        review: w.review,
        replaces,
        tests,
    })
}

/// The Claude Code tools a `via: hook` permission may name: the file tools and the searches, matched on the path
/// they read (04.95).
const HOOK_TOOLS: &[&str] = &["Read", "NotebookRead", "Edit", "MultiEdit", "Write", "NotebookEdit", "Grep", "Glob"];

/// Two sandbox entries setting one key from packs at the same depth of one level (resolutions 93, 175): which
/// one wins is not decided, unless both are lists (merged). Entries of two levels go to two settings files.
fn check_sandbox_keys(policies: &BTreeMap<RuleId, Policy>, packs: &BTreeMap<PackId, Pack>, ctx: &mut Ctx<'_>) {
    let level = |p: &Policy| {
        p.provenance.owner.pack().and_then(|id| packs.get(id)).map_or(Level::Project, |pk| pk.activation.level())
    };
    let mut seen: Vec<(&RuleId, &Policy, &SandboxEntry)> = Vec::new();
    for (id, p) in policies {
        let PolicyBody::Controls { sandbox, .. } = &p.body else {
            continue;
        };
        for e in sandbox {
            for (other_id, other, o) in &seen {
                let same_os = e.os.is_none() || o.os.is_none() || e.os == o.os;
                let lists = matches!(
                    (&e.value, &o.value),
                    (SandboxValue::Literal(Value::Array(_)), SandboxValue::Literal(Value::Array(_)))
                );
                let same_level = level(p) == level(other);
                if e.key == o.key
                    && same_os
                    && !lists
                    && same_level
                    && p.provenance.owner.depth() == other.provenance.owner.depth()
                {
                    ctx.issues.error(
                        &p.provenance.file,
                        "/sandbox",
                        format!(
                            "{id} and {other_id} both set sandbox.{} from packs at the same depth (resolution 93)",
                            e.key
                        ),
                    );
                }
            }
            seen.push((id, p, e));
        }
    }
}

/// A `run` enforcement's timeout when it gives none (the spec gives only the bounds).
const DEFAULT_TIMEOUT_SECS: u32 = 300;

/// The key of a data `files_via` names that holds its mapping rules (04.129).
pub(crate) const RELATED_KEY: &str = "related";

fn key_op(op: wr::KeyOp) -> KeyOp {
    match op {
        wr::KeyOp::NoNewEntries => KeyOp::NoNewEntries,
        wr::KeyOp::NoRemovedEntries => KeyOp::NoRemovedEntries,
        wr::KeyOp::CoverageByPrefix => KeyOp::CoverageByPrefix,
        wr::KeyOp::StaysOn => KeyOp::StaysOn,
        wr::KeyOp::StaysOff => KeyOp::StaysOff,
        wr::KeyOp::Unchanged => KeyOp::Unchanged,
        wr::KeyOp::NoLoosen => KeyOp::NoLoosen,
        wr::KeyOp::AtLeast => KeyOp::AtLeast,
        wr::KeyOp::VersionAtLeast => KeyOp::VersionAtLeast,
        wr::KeyOp::ContainsAny => KeyOp::ContainsAny,
        wr::KeyOp::Satisfies => KeyOp::Satisfies,
        wr::KeyOp::SameMajor => KeyOp::SameMajor,
        wr::KeyOp::InSet => KeyOp::InSet,
    }
}

/// The one path a rule's scope names, when its files are a single literal path (no wildcard, brace set or
/// class): where a plain-text test case is written (04.83).
fn literal_path(scope: &Scope) -> Option<String> {
    let ScopeFiles::Matching(p) = &scope.files else {
        return None;
    };
    match p.entries() {
        [FilePattern::Glob { polarity: Polarity::Include, glob, .. }] => {
            let g = glob.as_str();
            (!g.is_empty() && !g.ends_with('/') && !g.contains(['*', '?', '[', '{'])).then(|| g.to_owned())
        }
        _ => None,
    }
}

fn rule_tests(t: &wr::RuleTests, scope: &Scope, file: &FileRef, ctx: &mut Ctx<'_>) -> RuleTests {
    let literal = literal_path(scope);
    let mut case = |list: &str, i: usize, c: &wr::Case| -> Option<RuleCase> {
        let text = |text: &String, code: Option<String>, ctx: &mut Ctx<'_>| match &literal {
            Some(path) => Some(RuleCase::Text { path: path.clone(), text: text.clone(), code }),
            None => {
                ctx.issues.error(
                    file,
                    format!("/tests/{list}/{i}"),
                    "a text case is written at the rule's scope when it is one literal path; give a fixture {files: {<path>: <text>}} (04.83)",
                );
                None
            }
        };
        match c {
            wr::Case::Text(t) => text(t, None, ctx),
            wr::Case::Coded(c) => text(&c.text, Some(c.code.clone()), ctx),
            wr::Case::Fixture(fx) => Some(RuleCase::Fixture {
                head: fx.head.clone().unwrap_or_default().into_iter().collect(),
                files: fx.files.clone().into_iter().collect(),
                code: fx.code.clone(),
            }),
        }
    };
    let matching = t.match_.iter().flatten().enumerate().filter_map(|(i, c)| case("match", i, c)).collect();
    let not_matching = t.no_match.iter().flatten().enumerate().filter_map(|(i, c)| case("no_match", i, c)).collect();
    let mut deps = Vec::new();
    for (i, d) in t.deps.iter().flatten().enumerate() {
        if let Some(e) = ecosystem(&d.ecosystem, file, format!("/tests/deps/{i}/ecosystem"), ctx) {
            deps.push(TestDep { ecosystem: e, name: d.name.clone(), version: d.version.clone() });
        }
    }
    RuleTests { matching, not_matching, deps }
}

fn decider(d: wp::Decider) -> Decider {
    match d {
        wp::Decider::EphemeralExec => Decider::EphemeralExec,
        wp::Decider::PackageAdd => Decider::PackageAdd,
        wp::Decider::PackageManager => Decider::PackageManager,
        wp::Decider::PreTurnChanges => Decider::PreTurnChanges,
    }
}

fn decision_name(d: Decision) -> &'static str {
    match d {
        Decision::Deny => "deny",
        Decision::Ask => "ask",
    }
}

fn decision(d: wp::Decision) -> Decision {
    match d {
        wp::Decision::Deny => Decision::Deny,
        wp::Decision::Ask => Decision::Ask,
    }
}

fn os(o: wp::Os) -> Os {
    match o {
        wp::Os::Macos => Os::Macos,
        wp::Os::Linux => Os::Linux,
    }
}

fn policy(id: RuleId, f: &Found, w: wp::PolicyFile, raw: &Value, ctx: &mut Ctx<'_>) -> Option<Policy> {
    let file = &f.file.file.clone();
    let at = At { file, pointer: "/when".into(), site: Site::Policy, default_file: None };
    let when = cond::plan(w.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
    let controls = w.permissions.is_some() || w.guards.is_some() || w.sandbox.is_some();
    let body = match (&w.behaviour, controls) {
        (Some(b), false) => {
            if b.count.is_none() && b.decides.is_none() {
                ctx.issues.error(
                    file,
                    "/behaviour",
                    "a behaviour counts calls (count) or decides calls (decides) (resolution 94)",
                );
            }
            PolicyBody::Behaviour(Behaviour { decision: decision(b.decision), spec: section(raw, "/behaviour") })
        }
        (None, true) => {
            let mut permissions = Vec::new();
            for (i, p) in w.permissions.iter().flatten().enumerate() {
                let via = match p.via {
                    Some(wp::Via::Hook) => Via::Hook,
                    Some(wp::Via::Settings) | None => Via::Settings,
                };
                let tool = p.rule.split_once('(').map_or(p.rule.as_str(), |(t, _)| t);
                if via == Via::Hook && !HOOK_TOOLS.contains(&tool) {
                    ctx.issues.error(
                        file,
                        ptr(&ptr("/permissions", i), "rule"),
                        format!(
                            "a via: hook permission names a file tool ({}), not {tool} (04.95)",
                            HOOK_TOOLS.join(", ")
                        ),
                    );
                }
                if via == Via::Settings && p.reason.is_some() {
                    ctx.issues.error(
                        file,
                        ptr(&ptr("/permissions", i), "reason"),
                        "reason is given only via: hook (04.95)",
                    );
                }
                permissions.push(Permission {
                    decision: decision(p.decision),
                    rule: p.rule.clone(),
                    via,
                    reason: p.reason.clone(),
                });
            }
            let mut guards = Vec::new();
            for (i, g) in w.guards.iter().flatten().enumerate() {
                let p = ptr("/guards", i);
                let commands = g.command.as_ref().map(|c| {
                    for (j, m) in c.clone().into_vec().iter().enumerate() {
                        if let Some(r) = &m.arg_regex
                            && let Err(e) = Pattern::new(r)
                        {
                            ctx.issues.error(file, format!("{p}/command/{j}/arg_regex"), e);
                        }
                    }
                    match raw.pointer(&ptr(&p, "command")) {
                        Some(Value::Array(a)) => a.iter().cloned().map(Section::new).collect(),
                        Some(v) => vec![Section::new(v.clone())],
                        None => Vec::new(),
                    }
                });
                if let Some(d) = g.decider.map(decider) {
                    if decision(g.decision) != d.decision() {
                        ctx.issues.error(
                            file,
                            ptr(&p, "decision"),
                            format!("{} decides {} (04.111)", d.as_str(), decision_name(d.decision())),
                        );
                    }
                    match (d.reads_fact(), g.fact.is_some()) {
                        (true, false) => {
                            ctx.issues.error(file, p.clone(), format!("{} needs fact (04.114)", d.as_str()))
                        }
                        (false, true) => {
                            ctx.issues.error(file, ptr(&p, "fact"), format!("{} reads no fact (04.114)", d.as_str()))
                        }
                        _ => {}
                    }
                }
                let decider = g.decider.map(|d| DeciderRef {
                    decider: decider(d),
                    fact: g.fact.as_deref().and_then(|x| super::eco::fact(x, file, ptr(&p, "fact"), ctx)),
                });
                let matches = match (commands, decider) {
                    (Some(c), None) => GuardMatch::Commands(c),
                    (None, Some(d)) => GuardMatch::Decider(d),
                    (Some(c), Some(d)) => GuardMatch::CommandsDecided(c, d),
                    (None, None) => {
                        ctx.issues.error(file, p, "a guard gives command, decider or both");
                        continue;
                    }
                };
                guards.push(Guard { decision: decision(g.decision), matches, reason: g.reason.clone() });
            }
            let mut sandbox = Vec::new();
            for (i, s) in w.sandbox.iter().flatten().enumerate() {
                let p = ptr("/sandbox", i);
                let value = match s.value.as_str().and_then(|v| v.strip_prefix('{')).and_then(|v| v.strip_suffix('}')) {
                    Some(name) => match ctx.code_ref::<kind::SandboxValue>(name, &f.owner, file, ptr(&p, "value")) {
                        Some(c) => SandboxValue::Found(c),
                        None => continue,
                    },
                    None => SandboxValue::Literal(s.value.clone()),
                };
                sandbox.push(SandboxEntry { key: s.key.clone(), value, os: s.os.map(os) });
            }
            PolicyBody::Controls { permissions, guards, sandbox }
        }
        _ => {
            ctx.issues.error(
                file,
                "",
                "a policy holds permissions, guards or sandbox, or a behaviour alone (02 item shape)",
            );
            return None;
        }
    };
    let asks = match &body {
        PolicyBody::Behaviour(b) => b.decision == Decision::Ask,
        PolicyBody::Controls { permissions, guards, .. } => {
            permissions.iter().any(|p| p.decision == Decision::Ask)
                || guards.iter().any(|g| g.decision == Decision::Ask)
        }
    };
    if w.review.is_some() && !asks {
        ctx.issues.error(file, "/review", "review is accepted only on a policy with an ask (04.92)");
    }
    let sandbox_only = matches!(&body, PolicyBody::Controls { permissions, guards, .. } if permissions.is_empty() && guards.is_empty());
    let has_tests = ["/tests/match", "/tests/no_match"]
        .iter()
        .any(|p| raw.pointer(p).and_then(Value::as_array).is_some_and(|a| !a.is_empty()));
    if !has_tests && !sandbox_only {
        ctx.issues.error(file, "", "a policy has tests, unless it is made only of sandbox entries (04.125)");
    }
    let tests = PolicyTests {
        matching: raw
            .pointer("/tests/match")
            .and_then(Value::as_array)
            .map(|a| a.iter().cloned().map(|v| PolicyCase(Section::new(v))).collect())
            .unwrap_or_default(),
        not_matching: raw
            .pointer("/tests/no_match")
            .and_then(Value::as_array)
            .map(|a| a.iter().cloned().map(|v| PolicyCase(Section::new(v))).collect())
            .unwrap_or_default(),
    };
    Some(Policy {
        id,
        provenance: f.provenance(),
        description: w.description,
        when,
        review: w.review,
        body,
        os_notes: w.os_notes.iter().flatten().map(|n| OsNote { os: os(n.os), says: n.says.clone() }).collect(),
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect(),
    })
}

fn capability(
    id: CapabilityId,
    f: &Found,
    w: wc::CapabilityFile,
    env: &Env<'_>,
    ctx: &mut Ctx<'_>,
) -> Option<Capability> {
    let ids = &env.capabilities;
    let file = &f.file.file.clone();
    let at = At { file, pointer: "/when".into(), site: Site::Capability, default_file: None };
    let when = cond::plan(w.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
    let user_level = f
        .owner
        .pack()
        .and_then(|p| env.packs.get(p))
        .is_some_and(|p| p.activation.level() == crate::model::items::Level::User);
    if user_level && when.atoms().iter().any(|a| a.kind() != AtomKind::Packs) {
        ctx.issues.error(file, "/when", "a user-level pack's capability conditions only on packs (02.19)");
    }
    let mut needs_tools = Vec::new();
    for (i, t) in w.needs.iter().flat_map(|n| n.tools.iter().flatten()).enumerate() {
        if let Some(t) = ctx.tool(t, file, format!("/needs/tools/{i}")) {
            needs_tools.push(t);
        }
    }
    let mut yields_to = Vec::new();
    for (i, y) in w.yields_to.iter().flatten().enumerate() {
        match CapabilityId::parse(y) {
            Ok(c) if ids.contains(y) => yields_to.push(c),
            Ok(_) => ctx.issues.error(file, ptr("/yields_to", i), format!("no capability {y} is loaded (02.54)")),
            Err(e) => ctx.issues.error(file, ptr("/yields_to", i), e.to_string()),
        }
    }
    Some(Capability {
        id,
        provenance: f.provenance(),
        description: w.description,
        relevant: w.relevant,
        threshold: w.threshold,
        deliver: match w.deliver {
            wc::Deliver::Inject => Deliver::Inject,
            wc::Deliver::OnDemand => Deliver::OnDemand,
        },
        text: w.text,
        when,
        needs_tools,
        yields_to,
        selected: w.tests.as_ref().and_then(|t| t.selected.clone()).unwrap_or_default(),
        not_selected: w.tests.as_ref().and_then(|t| t.not_selected.clone()).unwrap_or_default(),
        replaces: w.replaces.iter().flatten().filter_map(|r| CapabilityId::parse(r).ok()).collect(),
    })
}

fn setup(
    id: SetupId,
    (f, w, raw): (&FoundSetup, ws::SetupFile, &Value),
    env: &Env<'_>,
    ctx: &mut Ctx<'_>,
) -> Option<Setup> {
    let file = &f.found.file.file.clone();
    let owner = &f.found.owner;
    let here = Here { owner, file, env };
    let at = At { file, pointer: "/when".into(), site: Site::Setup, default_file: None };
    let when = cond::plan(w.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
    let mut actions = Vec::new();
    let mut seen: BTreeSet<ActionId> = BTreeSet::new();
    for (i, a) in w.actions.iter().enumerate() {
        let p = ptr("/actions", i);
        let action_id = match a.id.as_deref().map(ActionId::parse) {
            Some(Ok(x)) => {
                if !seen.insert(x.clone()) {
                    ctx.issues.error(file, ptr(&p, "id"), format!("two actions are named {x}"));
                }
                Some(x)
            }
            Some(Err(e)) => {
                ctx.issues.error(file, ptr(&p, "id"), e.to_string());
                None
            }
            None => None,
        };
        let mut after = Vec::new();
        for (j, x) in a.after.iter().flatten().enumerate() {
            match ActionId::parse(x) {
                Ok(x) if seen.contains(&x) => after.push(x),
                _ => ctx.issues.error(file, format!("{p}/after/{j}"), format!("no earlier action is named {x}")),
            }
        }
        let at = At { file, pointer: ptr(&p, "when"), site: Site::SetupAction, default_file: None };
        let action_when = cond::plan(a.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
        let step = if a.toml.is_some() {
            Some(SetupStep::Toml(section(raw, &ptr(&p, "toml"))))
        } else if a.json.is_some() {
            Some(SetupStep::Json(section(raw, &ptr(&p, "json"))))
        } else if a.yaml.is_some() {
            Some(SetupStep::Yaml(section(raw, &ptr(&p, "yaml"))))
        } else if a.ini.is_some() {
            Some(SetupStep::Ini(section(raw, &ptr(&p, "ini"))))
        } else if let Some(ig) = &a.ignore {
            for (j, r) in ig.unless.iter().flatten().enumerate() {
                if let Err(e) = Pattern::new(r) {
                    ctx.issues.error(file, format!("{p}/ignore/unless/{j}"), e);
                }
            }
            Some(SetupStep::Ignore(section(raw, &ptr(&p, "ignore"))))
        } else if let Some(t) = &a.tool_config {
            ctx.tool(&t.tool, file, format!("{p}/tool-config/tool"))
                .map(|tool| SetupStep::ToolConfig { tool, settings: t.settings.clone() })
        } else if let Some(add) = &a.add {
            match add {
                ws::Add::Packages(pk) => {
                    let mut list = Vec::new();
                    for (j, pkg) in pk.packages.iter().enumerate() {
                        let version = match &pkg.version {
                            Some(v) => match VersionRange::parse(v) {
                                Ok(r) => Some(r),
                                Err(e) => {
                                    ctx.issues.error(
                                        file,
                                        format!("{p}/add/packages/{j}/version"),
                                        format!("the version range {v:?} does not parse: {e}"),
                                    );
                                    continue;
                                }
                            },
                            None => None,
                        };
                        list.push(PackageSpec { name: pkg.name.clone(), version });
                    }
                    Some(SetupStep::AddPackages(list))
                }
                ws::Add::Tool(t) => ctx.tool(&t.tool, file, format!("{p}/add/tool")).map(SetupStep::AddTool),
            }
        } else if let Some(t) = &a.template {
            if !f.templates.contains_key(&t.template) {
                ctx.issues.error(
                    file,
                    format!("{p}/template/template"),
                    format!("the setup has no template {}", t.template),
                );
            }
            Some(SetupStep::Template { file: t.file.clone(), template: t.template.clone() })
        } else if let Some(o) = &a.operation {
            ctx.tool(&o.tool, file, format!("{p}/operation/tool")).and_then(|tool| {
                let op = op(&tool, (&o.op, 0), &here, format!("{p}/operation/op"), ctx)?;
                Some(SetupStep::Operation { tool, op, creates: o.creates.clone() })
            })
        } else if let Some(d) = &a.delete {
            Some(SetupStep::Delete(d.clone()))
        } else if let Some(x) = &a.extension {
            ctx.code_ref::<kind::SetupAction>(&x.name, owner, file, format!("{p}/extension/name"))
                .map(|code| SetupStep::Extension { code, value: x.value.clone() })
        } else {
            ctx.issues.error(file, p.clone(), "an action gives one step kind");
            None
        };
        if let Some(step) = step {
            actions.push(SetupAction {
                id: action_id,
                when: action_when,
                after,
                what: a.what.clone(),
                why: a.why.clone(),
                failed: a.failed.clone(),
                step,
            });
        }
    }
    Some(Setup {
        id,
        provenance: f.found.provenance(),
        title: w.title,
        order: w.order.unwrap_or(0),
        when,
        why: w.why,
        actions,
        templates: f.templates.clone(),
        replaces: w.replaces.iter().flatten().filter_map(|r| SetupId::parse(r).ok()).collect(),
    })
}

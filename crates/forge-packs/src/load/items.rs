//! Rules and policies (spec 04), capabilities and setups (spec 05): compiled, then checked against each other
//! (replaces 02.20–02.22, `keys` setup references) and linted (warnings, 02.60).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::ids::{ActionId, CapabilityId, EcosystemId, LanguageId, OpName, PackId, RuleId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found, globs};
use crate::model::Owner;
use crate::model::code::{Builtin, kind};
use crate::model::condition::{AtomKind, Site};
use crate::model::grep::{Grep, RecordSyntax, Records};
use crate::model::items::{
    Action, AstGrep, Capability, DeciderRef, Decision, Enforcement, FileTool, FilesVia, Fix, Guard, Hint, Level, Need,
    OsNote, Pack, Permission, Policy, PolicyBody, Rule, RuleCase, RuleTests, RunCheck, SandboxEntry, SandboxValue,
    Scope, ScopeFiles, Scratch, Setup, SetupAction, SetupStep, TestDep, ToolCheck, TypeSpec, TypeTest, Via,
};
use crate::model::keys::{KeyAssert, Keys};
use crate::model::support::Tool;
use crate::model::values::{FilePattern, FilePatterns, Pattern, Polarity};
use crate::wire::{Kind, capability as wc, policy as wp, rule as wr, setup as ws};

/// The item files found in the layout.
pub(crate) struct Gathered {
    pub(crate) rules: Vec<Found>,
    pub(crate) policies: Vec<Found>,
    pub(crate) capabilities: Vec<Found>,
    pub(crate) setups: Vec<Found>,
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
    ctx.names.capabilities = found.capabilities.iter().filter_map(|f| CapabilityId::parse(&f.id).ok()).collect();
    let env = Env { tools, packs, grammars };
    let mut items = Items::default();
    let mut setup_refs = Vec::new();
    let mut replaces: Vec<(FileRef, Owner, String, ItemClass, Vec<String>)> = Vec::new();
    for f in found.rules {
        let Some(w) =
            ctx.reader.read::<wr::RuleFile>(Kind::Rule, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)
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
        if let Some(rule) = rule(id.clone(), (&f, w), &env, &mut setup_refs, ctx) {
            items.rules.insert(id, rule);
        }
    }
    for f in found.policies {
        let Some(w) =
            ctx.reader.read::<wp::PolicyFile>(Kind::Policy, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)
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
        if let Some(p) = policy(id.clone(), &f, w, ctx) {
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
        let file = f.file.file.clone();
        let Some((w, _)) =
            ctx.reader.read_raw::<ws::SetupFile>(Kind::Setup, &file, f.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let Ok(id) = SetupId::parse(&f.id) else {
            continue;
        };
        replaces.push((
            file.clone(),
            f.owner.clone(),
            f.id.clone(),
            ItemClass::Setup,
            w.replaces.clone().unwrap_or_default(),
        ));
        if let Some(s) = setup(id.clone(), (&f, w), &env, ctx) {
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

fn action(a: &wr::Action, here: &Here<'_>, pointer: String, ctx: &mut Ctx<'_>) -> Option<Action> {
    let (owner, file) = (here.owner, here.file);
    match a {
        wr::Action::Tool(t) => {
            let tool = ctx.resolve::<ToolId>(&t.tool, file, ptr(&pointer, "tool"))?;
            op(&tool, (&t.op, t.args.as_ref().map_or(0, Vec::len)), here, ptr(&pointer, "op"), ctx)
                .map(|op| Action::Tool { tool, op, args: t.args.clone().unwrap_or_default() })
        }
        wr::Action::Function(f) => match ctx.builtin(&f.function, true) {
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
                tools.push(ctx.resolve::<ToolId>(t, file, ptr(&ptr(&pointer, "tools"), i))?);
            }
            Some(Action::Shell { script: s.shell.clone(), tools })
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
    let fits = args == params || (args > params && decl.rest);
    if !fits {
        ctx.issues.error(file, pointer, format!("{tool} {n} takes {params} argument(s), {args} given"));
    }
    Some(n)
}

fn where_test(w: &wr::Where) -> TypeTest {
    let specs = |s: &crate::wire::OneOrMany<wr::TypeSpec>| {
        let list = |p: &Option<crate::wire::OneOrMany<String>>| {
            p.clone().map(crate::wire::OneOrMany::into_vec).unwrap_or_default()
        };
        s.clone()
            .into_vec()
            .iter()
            .map(|t| TypeSpec { package: list(&t.package), module: list(&t.module), name: list(&t.name) })
            .collect()
    };
    match w {
        wr::Where::Type(s) => TypeTest::Type(specs(s)),
        wr::Where::Declared(s) => TypeTest::Declared(specs(s)),
        wr::Where::Deprecated(_) => TypeTest::Deprecated,
    }
}

/// A rule file: its scope, `when`, enforcements, fix and hint, each converted by its own function below; the
/// cross-checks of 04 are in [`super::checks::rule`].
fn rule(
    id: RuleId,
    (f, w): (&Found, wr::RuleFile),
    env: &Env<'_>,
    setup_refs: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Rule> {
    let file = &f.file.file;
    let here = Here { owner: &f.owner, file, env };
    let scope = scope(w.scope.as_ref(), file, ctx);
    let when = ctx.run(w.when.as_ref(), file, "/when".into(), Site::Rule);
    super::checks::rule(&w, &super::checks::Subject { file, tools: env.tools, when: &when }, ctx);
    let enforce = w
        .enforce
        .iter()
        .enumerate()
        .filter_map(|(i, e)| enforcement(e, ptr("/enforce", i), (&here, &scope), setup_refs, ctx))
        .collect();
    stand_ins_stand_in(&w.enforce, file, ctx);
    let fix = w.fix.as_ref().and_then(|fx| fix(fx, &here, ctx));
    let hint = hint(w.hint.clone(), w.accept_hint.is_some(), file, ctx);
    let replaces = w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect();
    let tests = w.tests.as_ref().map(|t| rule_tests(t, &scope, file, ctx)).unwrap_or_default();
    Some(Rule {
        id,
        provenance: f.provenance(),
        description: w.description,
        scope,
        when,
        unmet: w.unmet,
        severity: w.severity.unwrap_or_default(),
        enforce,
        fix,
        hint,
        review: w.review,
        replaces,
        tests,
    })
}

/// A rule's `scope`: its language, files and whether it judges scratch files.
fn scope(s: Option<&wr::Scope>, file: &FileRef, ctx: &mut Ctx<'_>) -> Scope {
    let language = s.and_then(|s| s.language.as_deref()).and_then(|l| ctx.resolve(l, file, "/scope/language".into()));
    let files = match s.and_then(|s| s.files.as_ref()) {
        Some(list) => ScopeFiles::Matching(patterns(Some(list), file, "/scope/files".into(), ctx)),
        None => ScopeFiles::All,
    };
    let scratch = if s.and_then(|s| s.scratch).is_some() { Scratch::Included } else { Scratch::Repository };
    Scope { language, files, scratch }
}

/// One enforcement, by its kind.
fn enforcement(
    e: &wr::Enforcement,
    p: String,
    (here, scope): (&Here<'_>, &Scope),
    setup_refs: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Enforcement> {
    match e {
        wr::Enforcement::AstGrep(a) => Some(Enforcement::AstGrep(ast_grep(a, ptr(&p, "ast-grep"), here, scope, ctx))),
        wr::Enforcement::Grep(g) => Some(Enforcement::Grep(Box::new(grep(g, ptr(&p, "grep"), here.file, ctx)))),
        wr::Enforcement::Tool(t) => tool_check(t, ptr(&p, "tool"), here, ctx).map(Enforcement::Tool),
        wr::Enforcement::Keys(k) => Some(Enforcement::Keys(keys(k, ptr(&p, "keys"), here.file, setup_refs, ctx))),
        wr::Enforcement::Files(fl) => Some(Enforcement::Files(Box::new(fl.clone()))),
        wr::Enforcement::Run(r) => run_check(r, ptr(&p, "run"), here, ctx).map(|r| Enforcement::Run(Box::new(r))),
    }
}

/// An `ast-grep` enforcement: its rule is compiled against the scope language's grammar once the grammars
/// load.
fn ast_grep(a: &wr::AstGrep, p: String, here: &Here<'_>, scope: &Scope, ctx: &mut Ctx<'_>) -> AstGrep {
    let file = here.file;
    let mut rule_obj = Map::new();
    rule_obj.insert("rule".into(), Value::Object(a.rule.clone()));
    for (k, v) in [("constraints", &a.constraints), ("utils", &a.utils)] {
        if let Some(v) = v {
            rule_obj.insert(k.into(), Value::Object(v.clone()));
        }
    }
    match scope.language.as_ref().and_then(|l| here.env.grammars.get(l).cloned().flatten()) {
        Some(grammar) => ctx.ast_grep_checks.push(super::AstGrepCheck {
            file: file.clone(),
            pointer: ptr(&p, "rule"),
            grammar,
            rule: Value::Object(rule_obj.clone()),
        }),
        None => ctx.issues.error(file, p.clone(), "an ast-grep enforcement needs scope.language with a grammar"),
    }
    let needs = a
        .needs
        .iter()
        .flatten()
        .enumerate()
        .filter_map(|(j, n)| {
            let ecosystem = ctx.resolve::<EcosystemId>(&n.ecosystem, file, format!("{p}/needs/{j}/ecosystem"))?;
            Some(Need { ecosystem, name: n.name.clone() })
        })
        .collect();
    AstGrep {
        mode: a.mode.unwrap_or_default(),
        rule: rule_obj,
        where_: a.where_.iter().flatten().map(|(var, t)| (var.clone(), where_test(t))).collect(),
        needs,
        stand_in: a.stand_in.is_some(),
    }
}

/// A `grep` enforcement: its patterns compile (a table's once rendered); `records` reads its record syntax
/// from the data of that name.
fn grep(g: &wr::Grep, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Grep {
    let table = g.table.as_deref().and_then(|t| ctx.data_name(t, file, ptr(&p, "table")));
    let records = g.records.as_deref().and_then(|r| ctx.data_name(r, file, ptr(&p, "records"))).and_then(|data| {
        let entries = ctx.names.data.get(&data).cloned().unwrap_or_default();
        RecordSyntax::of(&entries).map_err(|e| ctx.issues.error(file, ptr(&p, "records"), e)).ok().map(|syntax| {
            Records {
                data,
                syntax,
                key: g.key.clone().unwrap_or_default(),
                after: g.after.clone(),
                installs: g.installs.clone(),
            }
        })
    });
    let list: Vec<(String, &str)> = g
        .pattern
        .iter()
        .map(|pt| (ptr(&p, "pattern"), pt.as_str()))
        .chain(
            g.patterns
                .iter()
                .flatten()
                .enumerate()
                .map(|(j, gp)| (format!("{p}/patterns/{j}/pattern"), gp.pattern.as_str())),
        )
        .collect();
    if list.is_empty() && table.is_none() && g.records.is_none() {
        ctx.issues.error(file, p.clone(), "a grep enforcement gives pattern, patterns, table or records");
    }
    for (pp, text) in list {
        // A table's patterns hold placeholders filled per entry; they compile once rendered.
        if table.is_some() && !crate::model::values::placeholders(text).is_empty() {
            continue;
        }
        if let Err(m) = Pattern::new(text) {
            ctx.issues.error(file, pp, m);
        }
    }
    Grep {
        mode: g.mode.unwrap_or_default(),
        pattern: g.pattern.clone(),
        patterns: g.patterns.clone().unwrap_or_default(),
        ignore_case: g.ignore_case == Some(true),
        prose: g.prose.is_some(),
        says: g.says.clone(),
        table,
        records,
    }
}

/// A `tool` enforcement (04.43): its tool has an audit, and declares a place for the codes and options it sets
/// (06.145, 06.146); its options are of its codes (04.127).
fn tool_check(t: &wr::ToolEnforcement, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<ToolCheck> {
    let file = here.file;
    let tool = ctx.resolve::<ToolId>(&t.tool, file, ptr(&p, "tool"))?;
    let spec = here.env.tools.get(&tool);
    if spec.is_some_and(|x| x.audit.is_none()) {
        ctx.issues.error(file, ptr(&p, "tool"), format!("the tool {tool} has no audit"));
        return None;
    }
    let codes = t.codes.clone().unwrap_or_default();
    if codes.is_empty() && t.settings.as_ref().is_none_or(Map::is_empty) {
        ctx.issues.error(file, p.clone(), "a tool enforcement switches codes on, gives settings, or both (04.43)");
    }
    let places = spec.map(Tool::code_places);
    if !codes.is_empty() && places.is_some_and(|c| !c.codes) {
        ctx.issues.error(
            file,
            ptr(&p, "codes"),
            format!("the tool {tool} declares no place for codes (audit.effective.at), so a rule cannot switch its codes on (06.145)"),
        );
    }
    for code in t.options.iter().flat_map(|o| o.keys()).filter(|c| !codes.contains(*c)) {
        ctx.issues.error(
            file,
            ptr(&ptr(&p, "options"), code),
            format!("{code} is not one of the enforcement's codes (04.127)"),
        );
    }
    if t.options.as_ref().is_some_and(|o| !o.is_empty()) && places.is_some_and(|c| !c.options) {
        ctx.issues.error(
            file,
            ptr(&p, "options"),
            format!("the tool {tool} declares no place for a code's options (audit.effective.at options) (06.146)"),
        );
    }
    Some(ToolCheck {
        tool,
        codes,
        settings: t.settings.clone().unwrap_or_default(),
        options: t.options.clone().unwrap_or_default(),
    })
}

/// A `keys` enforcement: its setup reference is checked once setups are compiled.
fn keys(k: &wr::Keys, p: String, file: &FileRef, setup_refs: &mut Vec<SetupRef>, ctx: &mut Ctx<'_>) -> Keys {
    let config = k.config.as_deref().and_then(|t| ctx.resolve::<ToolId>(t, file, ptr(&p, "config")));
    let setup = k.setup.as_ref().and_then(|s| match (SetupId::parse(&s.setup), ActionId::parse(&s.action)) {
        (Ok(setup), Ok(action)) => {
            setup_refs.push(SetupRef {
                file: file.clone(),
                pointer: ptr(&p, "setup"),
                setup: setup.clone(),
                action: action.clone(),
            });
            Some((setup, action))
        }
        _ => {
            ctx.issues.error(file, ptr(&p, "setup"), "setup names a setup id and an action id");
            None
        }
    });
    let asserts = k
        .assert
        .iter()
        .enumerate()
        .filter_map(|(j, a)| {
            KeyAssert::try_from(a.clone()).map_err(|why| ctx.issues.error(file, format!("{p}/assert/{j}"), why)).ok()
        })
        .collect();
    Keys {
        files: k.files.clone().unwrap_or_default(),
        config,
        pick: k.pick.unwrap_or_default(),
        absent: k.absent,
        setup,
        asserts,
    }
}

/// A `run` enforcement: its actions, file lists, `when`, and which files its `files` action gets (04.129).
fn run_check(r: &wr::Run, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<RunCheck> {
    let file = here.file;
    let whole = action(&r.whole, here, ptr(&p, "whole"), ctx);
    let files = r.files.as_ref().and_then(|a| action(a, here, ptr(&p, "files"), ctx));
    let format_stdin = r.format_stdin.as_ref().and_then(|a| action(a, here, ptr(&p, "format_stdin"), ctx));
    let when_changed = patterns(r.when_changed.as_ref(), file, ptr(&p, "when_changed"), ctx);
    let config_files = patterns(r.config_files.as_ref(), file, ptr(&p, "config_files"), ctx);
    let when = ctx.run(r.when.as_ref(), file, ptr(&p, "when"), Site::Enforcement);
    let files_via = files_via(r.files_via.as_ref(), whole.as_ref(), ptr(&p, "files_via"), file, ctx);
    Some(RunCheck {
        phase: r.phase,
        whole: whole?,
        files,
        format_stdin,
        when_changed,
        config_files,
        timeout: Duration::from_secs(u64::from(r.timeout.unwrap_or(DEFAULT_TIMEOUT_SECS))),
        when,
        files_via,
        fail_on_warnings: r.fail_on_warnings.is_some(),
    })
}

/// A run's `files_via` (04.129): the data whose related-file rules map the changes (a file whose rules do not read is
/// reported with the data), or its tool operation, which needs one (resolution 68).
fn files_via(
    via: Option<&wr::FilesVia>,
    whole: Option<&Action>,
    p: String,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> FilesVia {
    match via {
        None => FilesVia::Changed,
        Some(wr::FilesVia::Data(d)) => {
            let Some((name, _)) = ctx.data_entry(&format!("{}.{RELATED_KEY}", d.data), file, ptr(&p, "data")) else {
                return FilesVia::Changed;
            };
            ctx.related_data.insert(name.clone());
            let rules = ctx
                .names
                .data
                .get(&name)
                .and_then(|entries| entries.get(RELATED_KEY))
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            FilesVia::Data(name, rules)
        }
        Some(wr::FilesVia::Tool(_)) => {
            if !matches!(whole, Some(Action::Tool { .. })) {
                ctx.issues.error(file, p, "files_via: tool needs a tool operation (resolution 68)");
            }
            FilesVia::Tool
        }
    }
}

/// 04.42: a stand-in stands in for the rule's `tool` enforcements; a rule without one has nothing to stand in for.
fn stand_ins_stand_in(enforce: &[wr::Enforcement], file: &FileRef, ctx: &mut Ctx<'_>) {
    if enforce.iter().any(|e| matches!(e, wr::Enforcement::Tool(_))) {
        return;
    }
    for (i, e) in enforce.iter().enumerate() {
        if let wr::Enforcement::AstGrep(a) = e
            && a.stand_in.is_some()
        {
            ctx.issues.error(file, ptr("/enforce", i), "stand_in needs a tool enforcement in the same rule (04.42)");
        }
    }
}

/// A rule's `fix` (04.79): none when its `apply` does not resolve.
fn fix(fx: &wr::Fix, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<Fix> {
    let apply = action(&fx.apply, here, "/fix/apply".into(), ctx)?;
    let check = fx.check.as_ref().and_then(|a| action(a, here, "/fix/check".into(), ctx));
    let when_changed = fx.when_changed.as_ref().map(|w| patterns(Some(w), here.file, "/fix/when_changed".into(), ctx));
    Some(Fix {
        apply,
        check,
        when_changed,
        requires: fx.requires.clone().unwrap_or_default(),
        unless_new_dependency: fx.unless_new_dependency.clone(),
        applied: fx.applied.clone(),
        needed: fx.needed.clone(),
        reports: fx.reports.is_some(),
    })
}

/// A rule's hint (04.19): a text, or the accept hint, not both.
fn hint(text: Option<String>, accept: bool, file: &FileRef, ctx: &mut Ctx<'_>) -> Hint {
    match (text, accept) {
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
    }
}

/// Two sandbox entries setting one key from packs at the same depth of one level (resolutions 93, 175): which
/// one wins is not decided, unless both are lists (merged) or both set the same value. Entries of two levels go to two
/// settings files.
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
                    && e.value != o.value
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

/// A `run` enforcement's timeout when it gives none (04, 08.6).
const DEFAULT_TIMEOUT_SECS: u32 = 300;

/// The key of a data `files_via` names that holds its mapping rules (04.129).
pub(crate) const RELATED_KEY: &str = "related";

/// The one path a rule's scope names, when its files are a single literal path (no wildcard, brace set or
/// class): where a plain-text test case is written (04.83).
fn literal_path(scope: &Scope) -> Option<String> {
    let ScopeFiles::Matching(p) = &scope.files else {
        return None;
    };
    match p.entries() {
        [FilePattern::Glob { polarity: Polarity::Include, glob, .. }] => {
            let g = glob.as_str();
            (!g.is_empty() && !g.ends_with('/') && !forge_core::glob::has_wildcard(g)).then(|| g.to_owned())
        }
        _ => None,
    }
}

fn rule_tests(t: &wr::RuleTests, scope: &Scope, file: &FileRef, ctx: &mut Ctx<'_>) -> RuleTests {
    let literal = literal_path(scope);
    let mut case = |list: &str, i: usize, c: &wr::Case| -> Option<RuleCase> {
        let text = |text: &String, ctx: &mut Ctx<'_>| match &literal {
            Some(path) => Some(RuleCase::Text { path: path.clone(), text: text.clone() }),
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
            wr::Case::Text(t) => text(t, ctx),
            wr::Case::Fixture(fx) => Some(RuleCase::Fixture {
                head: fx.head.clone().unwrap_or_default().into_iter().collect(),
                files: fx.files.clone().into_iter().collect(),
            }),
        }
    };
    let matching = t.match_.iter().flatten().enumerate().filter_map(|(i, c)| case("match", i, c)).collect();
    let not_matching = t.no_match.iter().flatten().enumerate().filter_map(|(i, c)| case("no_match", i, c)).collect();
    let mut deps = Vec::new();
    for (i, d) in t.deps.iter().flatten().enumerate() {
        if let Some(e) = ctx.resolve::<EcosystemId>(&d.ecosystem, file, format!("/tests/deps/{i}/ecosystem")) {
            deps.push(TestDep { ecosystem: e, name: d.name.clone(), version: d.version.clone() });
        }
    }
    RuleTests { matching, not_matching, deps }
}

fn policy(id: RuleId, f: &Found, w: wp::PolicyFile, ctx: &mut Ctx<'_>) -> Option<Policy> {
    let file = &f.file.file.clone();
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Policy);
    let controls = w.permissions.is_some() || w.guards.is_some() || w.sandbox.is_some();
    let body = match (&w.behaviour, controls) {
        (Some(b), false) => {
            if b.kinds.is_empty() {
                ctx.issues.error(
                    file,
                    "/behaviour",
                    "a behaviour counts calls (count) or decides calls (decides) (resolution 94)",
                );
            }
            PolicyBody::Behaviour(b.clone())
        }
        (None, true) => {
            let mut permissions = Vec::new();
            for (i, p) in w.permissions.iter().flatten().enumerate() {
                let via = p.via.unwrap_or_default();
                let tool = p.rule.split_once('(').map_or(p.rule.as_str(), |(t, _)| t);
                if via == Via::Hook && tool.parse::<FileTool>().is_err() {
                    ctx.issues.error(
                        file,
                        ptr(&ptr("/permissions", i), "rule"),
                        format!(
                            "a via: hook permission names a file tool ({}), not {tool} (04.95)",
                            <FileTool as strum::VariantNames>::VARIANTS.join(", ")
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
                    decision: p.decision,
                    rule: p.rule.clone(),
                    via,
                    reason: p.reason.clone(),
                });
            }
            let mut guards = Vec::new();
            for (i, g) in w.guards.iter().flatten().enumerate() {
                let p = ptr("/guards", i);
                let commands = g.command.clone().map(crate::wire::OneOrMany::into_vec);
                let mut decider = None;
                if let Some(name) = &g.decider {
                    let Some(d) = ctx.builtin(name, false) else {
                        ctx.issues.error(file, ptr(&p, "decider"), format!("no decider {name} (04.111)"));
                        continue;
                    };
                    let Builtin::Decider { decision, reads_fact } = d.builtin() else { continue };
                    if g.decision != decision {
                        ctx.issues.error(
                            file,
                            ptr(&p, "decision"),
                            format!("{name} decides {} (04.111)", <&str>::from(decision)),
                        );
                    }
                    match (reads_fact, g.fact.is_some()) {
                        (true, false) => ctx.issues.error(file, p.clone(), format!("{name} needs fact (04.114)")),
                        (false, true) => {
                            ctx.issues.error(file, ptr(&p, "fact"), format!("{name} reads no fact (04.114)"))
                        }
                        _ => {}
                    }
                    let fact = g.fact.as_deref().and_then(|x| ctx.resolve(x, file, ptr(&p, "fact")));
                    decider = Some(DeciderRef { decider: d, fact });
                }
                if commands.is_none() && decider.is_none() {
                    ctx.issues.error(file, p, "a guard gives command, decider or both");
                    continue;
                }
                guards.push(Guard { decision: g.decision, commands, decider, reason: g.reason.clone() });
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
                sandbox.push(SandboxEntry { key: s.key.clone(), value, os: s.os });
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
    let tests = w.tests.unwrap_or_default();
    if tests.matching.is_empty() && tests.not_matching.is_empty() && !sandbox_only {
        ctx.issues.error(file, "", "a policy has tests, unless it is made only of sandbox entries (04.125)");
    }
    Some(Policy {
        id,
        provenance: f.provenance(),
        description: w.description,
        when,
        review: w.review,
        body,
        os_notes: w.os_notes.iter().flatten().map(|n| OsNote { os: n.os, says: n.says.clone() }).collect(),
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
    let file = &f.file.file.clone();
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Capability);
    let user_level = f
        .owner
        .pack()
        .and_then(|p| env.packs.get(p))
        .is_some_and(|p| p.activation.level() == crate::model::items::Level::User);
    if user_level && when.atoms().iter().any(|a| a.kind() != AtomKind::Packs) {
        ctx.issues.error(file, "/when", "a user-level pack's capability conditions only on packs (02.19)");
    }
    let mut yields_to = Vec::new();
    for (i, y) in w.yields_to.iter().flatten().enumerate() {
        yields_to.extend(ctx.resolve::<CapabilityId>(y, file, ptr("/yields_to", i)));
    }
    Some(Capability {
        id,
        provenance: f.provenance(),
        description: w.description,
        relevant: w.relevant,
        threshold: w.threshold,
        deliver: w.deliver,
        text: w.text,
        when,
        yields_to,
        replaces: w.replaces.iter().flatten().filter_map(|r| CapabilityId::parse(r).ok()).collect(),
    })
}

fn setup(id: SetupId, (f, w): (&Found, ws::SetupFile), env: &Env<'_>, ctx: &mut Ctx<'_>) -> Option<Setup> {
    let file = &f.file.file;
    let here = Here { owner: &f.owner, file, env };
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Setup);
    let mut seen: BTreeSet<ActionId> = BTreeSet::new();
    let actions = w
        .actions
        .iter()
        .enumerate()
        .filter_map(|(i, a)| setup_action(a, ptr("/actions", i), (&here, f), &mut seen, ctx))
        .collect();
    Some(Setup {
        id,
        provenance: f.provenance(),
        title: w.title,
        order: w.order.unwrap_or(0),
        when,
        why: w.why,
        actions,
        templates: f.templates.clone(),
        replaces: w.replaces.iter().flatten().filter_map(|r| SetupId::parse(r).ok()).collect(),
    })
}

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
    let when = ctx.plan(a.when.as_ref(), file, ptr(&p, "when"), Site::SetupAction);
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
    if edit.is_some() {
        return edit;
    }
    if let Some(add) = &a.add {
        return ctx.resolve::<ToolId>(&add.tool, file, format!("{p}/add/tool")).map(SetupStep::AddTool);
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
        let op = op(&tool, (&o.op, 0), here, format!("{p}/operation/op"), ctx)?;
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

//! A rule file (spec 04): its scope, actions, enforcements, fix and tests.

use std::collections::BTreeMap;

use forge_core::keypath::Segments;

use super::enforce::{ast_grep, grep, keys, run_check, tool_check};
use super::{Env, Here, SetupRef, patterns};
use crate::ids::{EcosystemId, OpName, RuleId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::Owner;
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::items::{Action, Enforcement, Fix, Rule, RuleCase, RuleTests, Scope, ScopeFiles, Scratch, TestDep};
use crate::model::values::{FilePattern, Polarity};
use crate::wire::rule as wr;

pub(super) fn action(a: &wr::Action, here: &Here<'_>, pointer: String, ctx: &mut Ctx<'_>) -> Option<Action> {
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
            let settings = setting_keys(&s.shell, here, &ptr(&pointer, "shell"), ctx)?;
            Some(Action::Shell { script: s.shell.clone(), tools, settings })
        }
    }
}

/// The keys of a shell command's `{setting.<key>}` placeholders, each one its pack's `settings` Shape declares
/// (04.73); `None` when one is not.
fn setting_keys(script: &str, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<BTreeMap<String, Segments>> {
    let shape = match here.owner {
        Owner::Pack(id) => here.env.settings.get(id),
        Owner::Project => None,
    };
    let mut out = BTreeMap::new();
    let mut ok = true;
    for written in forge_core::template::placeholders(script).into_iter().filter_map(|n| n.strip_prefix("setting.")) {
        let declared = Segments::parse(written).map_err(|e| format!("{{setting.{written}}}: {e}")).and_then(|key| {
            if shape.is_some_and(|s| s.declares(&key)) {
                Ok(key)
            } else {
                Err(format!("{{setting.{written}}} names a key the pack's settings do not declare (04.73)"))
            }
        });
        match declared {
            Ok(key) => {
                out.insert(written.to_owned(), key);
            }
            Err(why) => {
                ctx.issues.error(here.file, pointer, why);
                ok = false;
            }
        }
    }
    ok.then_some(out)
}

/// An operation of a tool, declared, taking `args` arguments.
pub(super) fn op(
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

/// A rule file: its scope, `when`, enforcements, fix and hint, each converted by its own function below; the
/// cross-checks of 04 are in [`crate::load::checks::rule`].
pub(super) fn rule(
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
    crate::load::checks::rule(&w, &crate::load::checks::Subject { file, tools: env.tools, when: &when }, ctx);
    let enforce = w
        .enforce
        .iter()
        .enumerate()
        .filter_map(|(i, e)| enforcement(e, ptr("/enforce", i), (&here, &scope), setup_refs, ctx))
        .collect();
    stand_ins_stand_in(&w.enforce, file, ctx);
    let fix = w.fix.as_ref().and_then(|fx| fix(fx, &here, ctx));
    let replaces = w.replaces.iter().flatten().filter_map(|r| RuleId::parse(r).ok()).collect();
    let tests = w.tests.as_ref().map(|t| rule_tests(t, &scope, file, ctx)).unwrap_or_default();
    let tools = (w.tools.iter().flatten().enumerate())
        .filter_map(|(i, t)| ctx.resolve::<ToolId>(t, file, ptr("/tools", i)))
        .collect();
    let rule = Rule {
        id,
        provenance: f.provenance(),
        description: w.description,
        scope,
        when,
        unmet: w.unmet,
        severity: w.severity.unwrap_or_default(),
        enforce,
        fix,
        hint: w.hint.clone(),
        review: w.review,
        replaces,
        tools,
        tests,
    };
    let named: Vec<&ToolId> = rule.all_tools().collect();
    let pack = rule.provenance.owner.pack();
    let missing = crate::load::checks::unnamed_tools(&rule.description, &named, pack, env.tools);
    if !missing.is_empty() {
        ctx.issues.error(file, "/tools", crate::load::checks::unnamed_issue(&missing));
    }
    Some(rule)
}

/// A rule's `scope`: its language, files and whether it judges scratch files.
fn scope(s: Option<&wr::Scope>, file: &FileRef, ctx: &mut Ctx<'_>) -> Scope {
    let language = s.and_then(|s| s.language.as_deref()).and_then(|l| ctx.resolve(l, file, "/scope/language".into()));
    let files = match s.and_then(|s| s.files.as_ref()) {
        Some(list) => ScopeFiles::Matching(patterns(Some(list), file, "/scope/files".into(), ctx)),
        None => ScopeFiles::All,
    };
    let scratch = if s.and_then(|s| s.scratch).is_some() { Scratch::Included } else { Scratch::Repository };
    let unformatted = s.and_then(|s| s.unformatted).is_some();
    Scope { language, files, scratch, unformatted }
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

/// A rule's `fix` (04.78): none when its `apply` does not resolve.
fn fix(fx: &wr::Fix, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<Fix> {
    let apply = action(&fx.apply, here, "/fix/apply".into(), ctx)?;
    Some(Fix { apply, reports: fx.reports.is_some() })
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
            (glob.is_literal() && !g.is_empty() && !g.ends_with('/')).then(|| g.to_owned())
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
    let failing = t
        .fails
        .iter()
        .flatten()
        .map(|f| {
            let case = RuleCase::Fixture {
                head: f.head.clone().unwrap_or_default().into_iter().collect(),
                files: f.files.clone().into_iter().collect(),
            };
            (case, f.says.clone())
        })
        .collect();
    RuleTests { matching, not_matching, failing, deps }
}

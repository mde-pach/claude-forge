//! A rule file (spec 04): its scope, actions, enforcements, fix and tests.

use super::action::{action, declared};
use super::enforce::{ast_grep, run_check, tool_check};
use super::grep::grep;
use super::settings::settings;
use super::{Env, Here, SetupRef, patterns};
use crate::ids::{RuleId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Found};
use crate::model::condition::Site;
use crate::model::items::{
    Action, Enforcement, Fix, Phase, Rule, RuleCase, RuleTests, Scope, ScopeFiles, Scratch, Takes,
};
use crate::model::tool_findings::Prepared;
use crate::model::values::{FilePattern, Polarity};
use crate::wire::rule as wr;

/// A rule file: its scope, `when`, enforcements, fix and hint, each converted by its own function below; the
/// cross-checks of 04 are in [`crate::load::checks::rule`].
pub(super) fn rule(
    id: RuleId,
    (f, w): (&Found, wr::RuleFile),
    env: &Env<'_>,
    setup_refs: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Rule {
    let file = &f.file.file;
    let here = Here { owner: &f.owner, file, env };
    let scope = scope(w.scope.as_ref(), file, ctx);
    let when = ctx.run(w.when.as_ref(), file, "/when".into(), Site::Rule);
    crate::load::checks::rule(&w, &crate::load::checks::Subject { file, tools: env.tools, when: &when }, ctx);
    let enforce = w
        .enforce
        .iter()
        .enumerate()
        .filter_map(|(i, e)| enforcement(e, ptr("/enforce", i), (&here, &scope, w.scope.as_ref()), setup_refs, ctx))
        .collect::<Vec<_>>();
    stand_ins_stand_in(&w.enforce, file, ctx);
    let fix = w.fix.as_ref().and_then(|fx| fix(fx, &enforce, &here, ctx));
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
    rule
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
    (here, scope, written): (&Here<'_>, &Scope, Option<&wr::Scope>),
    setup_refs: &mut Vec<SetupRef>,
    ctx: &mut Ctx<'_>,
) -> Option<Enforcement> {
    match e {
        wr::Enforcement::AstGrep(a) => ast_grep(a, ptr(&p, "ast-grep"), here, scope, ctx).map(Enforcement::AstGrep),
        wr::Enforcement::Grep(g) => Some(Enforcement::Grep(Box::new(grep(g, ptr(&p, "grep"), here.file, ctx)))),
        wr::Enforcement::Tool(t) => tool_check(t, ptr(&p, "tool"), here, ctx).map(Enforcement::Tool),
        wr::Enforcement::Settings(s) => settings(s, &p, (here.file, here.env.tools, written), setup_refs, ctx)
            .map(|s| Enforcement::Settings(Box::new(s))),
        wr::Enforcement::Files(f) => {
            super::files::files(f, &p, here.file, ctx).map(|f| Enforcement::Files(Box::new(f)))
        }
        wr::Enforcement::Run(r) => run_check(r, p, here, ctx).map(|r| Enforcement::Run(Box::new(r))),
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

/// A rule's `fix` (04.78): none when its action does not resolve.
fn fix(fx: &wr::Action, enforce: &[Enforcement], here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<Fix> {
    let mut apply = action(fx, here, "/fix", ctx)?;
    let mut reports = false;
    if let Action::Tool { tool, op, takes, .. } = &mut apply
        && let Some(does) = declared(tool, op, here)
    {
        // its result is the lint's, what is new taken as there (04.81)
        let lint = enforce.iter().filter_map(Enforcement::run).filter(|r| r.phase == Phase::Lint);
        if let Some(Action::Tool { tool: lints, takes: lint, .. }) = lint.filter_map(|r| r.on_files.as_ref()).next()
            && lints == tool
            && does.findings.is_some()
        {
            reports = true;
            *takes = Takes { codes: takes.codes.take(), ..lint.clone() };
        }
        if takes.codes.is_some() && !reports && !does.prepares.values().any(Prepared::names_a_code) {
            let why = format!(
                "{tool}/{op} is not told the codes it fixes, and what it finds is not the result of a lint of the rule (04.68)"
            );
            ctx.issues.error(here.file, "/fix/codes", why);
        }
    }
    Some(Fix { apply, reports })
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
            wr::Case::Fixture { head, files } => Some(RuleCase::Fixture {
                head: head.clone().unwrap_or_default().into_iter().collect(),
                files: files.clone().into_iter().collect(),
            }),
        }
    };
    let matching = t.match_.iter().flatten().enumerate().filter_map(|(i, c)| case("match", i, c)).collect();
    let not_matching = t.no_match.iter().flatten().enumerate().filter_map(|(i, c)| case("no_match", i, c)).collect();
    let deps = t.deps.clone().unwrap_or_default();
    ctx.test_packages(&deps, "/tests/deps", file);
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

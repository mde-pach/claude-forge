//! A rule file (spec 04): its scope, actions, enforcements, fix and tests.

use super::action::{declared, runs};
use super::enforce::{ast_grep, format_check, run_check, tool_check};
use super::grep::grep;
use super::settings::settings;
use super::{Env, Here, SetupRef, patterns};
use crate::ids::{RuleId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::cond::At;
use crate::load::{Ctx, Found, file_test};
use crate::model::condition::Site;
use crate::model::items::{
    Action, Enforcement, Executable, Fix, Phase, Rule, RuleCase, RuleTests, Scope, ScopeFiles, Scratch, Takes,
};
use crate::model::tool_findings::Prepared;
use crate::model::values::{FilePattern, Polarity};
use crate::wire::OneOrMany;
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

/// A rule's `scope`.
fn scope(w: Option<&wr::Scope>, file: &FileRef, ctx: &mut Ctx<'_>) -> Scope {
    let scope = reads(w.map(|w| &w.reads), file, ctx);
    let scratch =
        if w.is_some_and(|w| w.outside_repository.is_some()) { Scratch::Included } else { Scratch::Repository };
    Scope { scratch, unformatted: w.is_some_and(|w| w.unformatted.is_some()), ..scope }
}

/// The files a `scope` reads, a rule's or a catalogue's.
pub(super) fn reads(w: Option<&wr::Reads>, file: &FileRef, ctx: &mut Ctx<'_>) -> Scope {
    let none = wr::Reads::default();
    let w = w.unwrap_or(&none);
    let language = w.language.as_deref().and_then(|l| ctx.resolve(l, file, "/scope/language".into()));
    let files = w.files.as_ref().map(OneOrMany::as_slice);
    let at = At { file, pointer: "/scope".to_owned(), site: () };
    let holds = file_test::held(&w.held, &at, &mut ctx.names, &mut ctx.issues).unwrap_or_default();
    if let (Some(files), Some(_)) = (files, &holds.key) {
        file_test::with_format(files, &at.sub("files"), &ctx.names, &mut ctx.issues);
    }
    let files = match files {
        Some(list) => ScopeFiles::Matching(patterns(list, file, "/scope/files".into(), ctx)),
        None => ScopeFiles::All,
    };
    Scope { language, files, holds, scratch: Scratch::Repository, unformatted: false }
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
        wr::Enforcement::AstGrep(a) => ast_grep(a, &p, here, scope, ctx).map(|a| Enforcement::AstGrep(Box::new(a))),
        wr::Enforcement::Grep(g) => grep(g, &p, here.file, ctx).map(|g| Enforcement::Grep(Box::new(g))),
        wr::Enforcement::Tool(t) => tool_check(t, &p, here, ctx).map(Enforcement::Tool),
        wr::Enforcement::Settings(s) => settings(s, &p, (here.file, here.env.tools, written), setup_refs, ctx)
            .map(|s| Enforcement::Settings(Box::new(s))),
        wr::Enforcement::Files(f) => {
            super::files::files(f, &p, here.file, ctx).map(|f| Enforcement::Files(Box::new(f)))
        }
        wr::Enforcement::Run(r) => run_check(r, &p, here, ctx).map(|r| Enforcement::Run(Box::new(r))),
        wr::Enforcement::Format(f) => format_check(f, &p, here, ctx).map(|r| Enforcement::Run(Box::new(r))),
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
            ctx.issues.error(file, ptr("/enforce", i), "stand_in needs a tool entry in the same rule (04.42)");
        }
    }
}

/// A rule's `fix` (04.78): none when its action does not resolve.
fn fix(fx: &wr::Action, enforce: &[Enforcement], here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<Fix> {
    let mut apply = runs(fx, here, "/fix", ctx)?;
    let mut reports = false;
    if let Action::Tool { tool, op, takes, .. } = &mut apply.action
        && let Some(does) = declared(tool, op, here)
    {
        // its result is the lint's, what is new taken as there (04.81)
        let lint = enforce.iter().filter_map(Enforcement::run).filter(|r| r.phase == Phase::Lint);
        let lint = lint.filter_map(|r| r.on_files.as_ref()).next();
        if let Some(Action::Tool { tool: lints, takes: lint, .. }) = lint.map(|runs| &runs.action)
            && lints == tool
            && does.findings.is_some()
        {
            reports = true;
            *takes = Takes { codes: takes.codes.take(), ..lint.clone() };
        }
        let told = !does.select.is_empty() || does.prepares.values().any(Prepared::names_a_code);
        if takes.codes.is_some() && !reports && !told {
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
    let mut case = |list: &str, i: usize, c: &wr::Case| match (c, &literal) {
        (wr::Case::Files(w), _) => Some(fixture(w.head.as_ref(), &w.files)),
        (wr::Case::Text(text), Some(path)) => Some(RuleCase::Text { path: path.clone(), text: text.clone() }),
        (wr::Case::Text(_), None) => {
            let why = "a text case is written at the rule's scope when it is one literal path; \
                       give files {files: {<path>: <text>}} (04.83)";
            ctx.issues.error(file, format!("/tests/{list}/{i}"), why);
            None
        }
    };
    let matching = t.match_.iter().flatten().enumerate().filter_map(|(i, c)| case("match", i, c)).collect();
    let not_matching = t.no_match.iter().flatten().enumerate().filter_map(|(i, c)| case("no_match", i, c)).collect();
    let deps = t.deps.clone().unwrap_or_default();
    ctx.test_packages(&deps, "/tests/deps", file);
    let failing = t.fails.iter().flatten().map(|f| (fixture(f.head.as_ref(), &f.files), f.says.clone())).collect();
    RuleTests { matching, not_matching, failing, deps }
}

/// The files of a case.
fn fixture(head: Option<&wr::CaseFiles>, files: &wr::CaseFiles) -> RuleCase {
    let texts = |files: Option<&wr::CaseFiles>| {
        let text = |file: &wr::CaseFile| match file {
            wr::CaseFile::Text(text) => text.clone(),
            wr::CaseFile::Executable(file) => file.text.clone(),
        };
        files.into_iter().flatten().map(|(path, file)| (path.clone(), text(file))).collect()
    };
    let executable = |files: Option<&wr::CaseFiles>| {
        let marked = files.into_iter().flatten().filter(|(_, file)| matches!(file, wr::CaseFile::Executable(_)));
        marked.map(|(path, _)| path.clone()).collect()
    };
    let marked = Executable { head: executable(head), files: executable(Some(files)) };
    RuleCase::Fixture { head: texts(head), files: texts(Some(files)), executable: marked }
}

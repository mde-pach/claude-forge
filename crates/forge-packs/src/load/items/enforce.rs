//! A rule's enforcements by kind (spec 04): `ast-grep`, `tool`, `run`, `shell` and `format`.

use super::action::{are_codes, judging};
use super::compile::Compile;
use super::{Here, RELATED_KEY, patterns};
use crate::ids::{DataName, EcosystemId, ToolId};
use crate::issues::ptr;
use crate::load::Ctx;
use crate::model::ast::AstRule;
use crate::model::file_set::RelatedRule;
use crate::model::items::{Action, AstGrep, Phase, RunCheck, Runs, Scope, Takes, ToolCheck};
use crate::model::support::{Formats, Tool};
use crate::model::values::FilePatterns;
use crate::wire::OneOrMany;
use crate::wire::file_test::DataRef;
use crate::wire::rule as wr;

/// An `ast-grep` enforcement: its rule is compiled for the grammar of its language, else the scope's, once the grammars
/// load.
pub(super) fn ast_grep(w: &wr::AstGrep, p: &str, here: &Here<'_>, scope: &Scope, ctx: &mut Ctx<'_>) -> Option<AstGrep> {
    let mut c = Compile { file: here.file, ctx };
    let of = c.entry_files(&w.entry, &[], p);
    let (search, at) = (&w.search, ptr(p, "ast-grep"));
    let language = of.as_ref()?.language.as_ref().or(scope.language.as_ref());
    let Some(grammar) = language.and_then(|l| here.env.grammars.get(l).cloned().flatten()) else {
        return c
            .refused(at, "ast-grep reads code: write the language, one with a grammar, in the scope or here (04.21)");
    };
    let rule = AstRule::new(grammar, &search.rule, search.constraints.as_ref(), search.utils.as_ref());
    let rule = match &w.fix {
        Some(_) if w.mode.is_some() => {
            return c.refused(ptr(p, "fix"), "the matches that mode counts are allowed: fix goes with none (04.135)");
        }
        Some(fix) => rule.replacing(fix, search.transform.as_ref()),
        None if search.transform.is_some() => {
            return c
                .refused(ptr(&at, "transform"), "transform makes a name for fix: write fix beside ast-grep (04.135)");
        }
        None => rule,
    };
    if search.where_.is_some() && w.mode.is_some() {
        c.refused::<()>(ptr(&at, "where"), "where is refused with a mode (04.27)");
    }
    let typed_by = search.typed_by.clone().unwrap_or_default();
    for (i, package) in typed_by.iter().enumerate() {
        let at = ptr(&ptr(&at, "typed_by"), i);
        if package.range.is_some() {
            let why = format!("{package} says versions: typed_by asks only that the package is installed (04.27)");
            c.refused::<()>(at.clone(), why);
        }
        c.ctx.resolve::<EcosystemId>(package.ecosystem.as_str(), c.file, at);
    }
    c.ctx.check_ast_rule(c.file, at, &rule);
    Some(AstGrep {
        of: of?,
        says: w.entry.says.clone(),
        mode: w.mode,
        rule,
        fixes: w.fix.is_some(),
        where_: search.where_.clone().unwrap_or_default().into_iter().collect(),
        typed_by,
        stand_in: w.stand_in.is_some(),
    })
}

/// A `tool` enforcement (04.43): its tool has an audit, and declares a place for the codes and options it sets
/// (06.145, 06.146); its options are of its codes (04.127).
pub(super) fn tool_check(t: &wr::ToolEnforcement, p: &str, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<ToolCheck> {
    let file = here.file;
    let tool = ctx.resolve::<ToolId>(&t.tool, file, ptr(p, "tool"))?;
    let spec = here.env.tools.get(&tool);
    let selects = spec.is_some_and(Tool::selects);
    if !selects && spec.is_some_and(|x| x.audit.is_none()) {
        let why = format!("the tool {tool} has no audit, and no operation of it says `select` (04.43)");
        ctx.issues.error(file, ptr(p, "tool"), why);
        return None;
    }
    let codes = t.codes.clone().unwrap_or_default();
    are_codes(&codes, &tool, here, |i| ptr(&ptr(p, "codes"), i), ctx);
    let own = spec.and_then(|x| x.config.as_ref()).is_some_and(|c| c.is_written() && c.extends.is_none());
    if (own || selects) && t.settings.is_some() {
        let why = format!("{tool}'s config extends no file, so Forge has none to write settings in (04.46)");
        ctx.issues.error(file, ptr(p, "settings"), why);
    }
    let places = spec.map(Tool::code_at);
    if !codes.is_empty() && !selects && places.is_some_and(<[_]>::is_empty) {
        ctx.issues.error(
            file,
            ptr(p, "codes"),
            format!("the tool {tool} declares no place for codes (config.codes), so a rule cannot switch its codes on (06.145)"),
        );
    }
    for code in t.options.iter().flat_map(|o| o.keys()).filter(|c| !codes.contains(*c)) {
        ctx.issues.error(
            file,
            ptr(&ptr(p, "options"), code),
            format!("{code} is not one of the enforcement's codes (04.127)"),
        );
    }
    if t.options.is_some() && places.is_some_and(|at| at.iter().all(|c| c.options_at.is_none())) {
        ctx.issues.error(
            file,
            ptr(p, "options"),
            format!("the tool {tool} declares no place for a code's options (config.codes options_at) (06.146)"),
        );
    }
    Some(ToolCheck {
        tool,
        codes,
        settings: t.settings.clone().unwrap_or_default(),
        options: t.options.clone().unwrap_or_default(),
    })
}

/// A `run` or `shell` entry (04.68): what it runs, on which files, and what makes it due.
pub(super) fn run_check(w: &wr::Run, p: &str, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<RunCheck> {
    let whole = judging(&w.whole, here, p, ctx);
    let on_files = w.on_files.as_ref().map(|a| {
        let p = ptr(p, "on_files");
        let runs = judging(a, here, &p, ctx)?;
        // 04.69: a tool that is given no files finds what changed itself
        if matches!(&runs.action, Action::Shell(script) if !script.takes_files()) {
            ctx.issues.error(here.file, ptr(&p, "shell"), "a shell command on some files names them: {files} (04.69)");
            return None;
        }
        Some(runs)
    });
    let files_via = w.files_via.as_ref().map(|via| related(via, ptr(p, "files_via"), here, ctx));
    let watched = w.when_changed.as_ref().map(OneOrMany::as_slice).unwrap_or_default();
    let when_changed = patterns(watched, here.file, ptr(p, "when_changed"), ctx);
    let of = Compile { file: here.file, ctx }.entry_files(&w.entry, &[], p);
    let whole = whole?;
    let on_files = match on_files {
        Some(runs) => {
            let runs = runs?;
            Some(Runs { timeout: runs.timeout.or(whole.timeout), ..runs })
        }
        None => None,
    };
    Some(RunCheck {
        of: of?,
        says: w.entry.says.clone(),
        phase: w.phase.unwrap_or(Phase::Lint),
        whole,
        on_files,
        files_via: files_via.flatten(),
        when_changed,
        formats: None,
    })
}

/// A `format` entry (04.79): the operations its tool says check, and write, the form of files; where none checks, the
/// one that prints a file formatted.
pub(super) fn format_check(w: &wr::Format, p: &str, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<RunCheck> {
    let of = Compile { file: here.file, ctx }.entry_files(&w.entry, &[], p);
    let at = ptr(p, "format");
    let tool = ctx.resolve::<ToolId>(&w.format, here.file, at.clone())?;
    // a tool whose own file has issues is reported there
    let spec = here.env.tools.get(&tool)?;
    let runs = |formats: Formats| {
        let op = spec.formats(formats)?.clone();
        Some(Runs::of(Action::Tool { tool: tool.clone(), op, args: Vec::new(), takes: Takes::default() }))
    };
    let Some(whole) = runs(Formats::Check).or_else(|| runs(Formats::Stdin)) else {
        let why = format!(
            "{tool} is no formatter: no operation of its file says `formats: check` or `formats: stdin` (04.79)"
        );
        ctx.issues.error(here.file, at, why);
        return None;
    };
    Some(RunCheck {
        of: of?,
        says: w.entry.says.clone(),
        phase: w.phase.unwrap_or(Phase::Format),
        whole,
        on_files: runs(Formats::Write),
        files_via: None,
        when_changed: FilePatterns::default(),
        formats: Some(tool),
    })
}

/// The data of a `files_via` (04.129) and its rules; those that do not read are reported with the data.
fn related(via: &DataRef, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<(DataName, Vec<RelatedRule>)> {
    let entry = ctx.data_entry(&format!("{}.{RELATED_KEY}", via.data), here.file, ptr(&p, "data"))?;
    let name = entry.data().clone();
    ctx.related_data.insert(name.clone());
    let rules = ctx.names.data.get(&name).and_then(|entries| entries.get(RELATED_KEY));
    let rules = rules.and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    Some((name, rules))
}

//! A rule's enforcements by kind (spec 04): `ast-grep`, `grep`, `tool` and `run`.

use std::time::Duration;

use forge_core::duration;
use serde_json::Map;

use super::action::{filter, judging};
use super::{Here, RELATED_KEY, patterns};
use crate::ids::{EcosystemId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::ast::AstRule;
use crate::model::condition::Site;
use crate::model::items::{Action, AstGrep, FilesVia, RunCheck, Scope, ToolCheck};
use crate::model::support::Tool;
use crate::model::values::Polarity;
use crate::wire::rule as wr;

/// An `ast-grep` enforcement: its rule is compiled against the scope language's grammar once the grammars
/// load.
pub(super) fn ast_grep(
    a: &wr::AstGrep,
    p: String,
    here: &Here<'_>,
    scope: &Scope,
    ctx: &mut Ctx<'_>,
) -> Option<AstGrep> {
    let file = here.file;
    let Some(grammar) = scope.language.as_ref().and_then(|l| here.env.grammars.get(l).cloned().flatten()) else {
        ctx.issues.error(file, p, "an ast-grep enforcement needs scope.language with a grammar");
        return None;
    };
    let rule = AstRule::new(grammar, &a.rule, a.constraints.as_ref(), a.utils.as_ref());
    ctx.check_ast_rule(file, ptr(&p, "rule"), &rule);
    let needs = a.needs.clone().unwrap_or_default();
    for (i, package) in needs.iter().enumerate() {
        let at = ptr(&ptr(&p, "needs"), i);
        if package.range.is_some() {
            let why = format!("{package} says versions: `needs` asks only that the package is installed (04.27)");
            ctx.issues.error(file, at.clone(), why);
        }
        ctx.resolve::<EcosystemId>(package.ecosystem.as_str(), file, at);
    }
    Some(AstGrep {
        mode: a.mode.unwrap_or_default(),
        rule,
        where_: a.where_.clone().unwrap_or_default().into_iter().collect(),
        needs,
        stand_in: a.stand_in.is_some(),
    })
}

/// A `tool` enforcement (04.43): its tool has an audit, and declares a place for the codes and options it sets
/// (06.145, 06.146); its options are of its codes (04.127).
pub(super) fn tool_check(t: &wr::ToolEnforcement, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<ToolCheck> {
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
    let own = spec.and_then(|x| x.config.as_ref()).is_some_and(|c| c.is_written() && c.extends.is_none());
    if own && t.settings.as_ref().is_some_and(|s| !s.is_empty()) {
        let why = format!("{tool}'s config extends no file, so Forge has none to write settings in (04.46)");
        ctx.issues.error(file, ptr(&p, "settings"), why);
    }
    let places = spec.map(Tool::code_at);
    if !codes.is_empty() && places.is_some_and(<[_]>::is_empty) {
        ctx.issues.error(
            file,
            ptr(&p, "codes"),
            format!("the tool {tool} declares no place for codes (config.codes), so a rule cannot switch its codes on (06.145)"),
        );
    }
    for code in t.options.iter().flat_map(|o| o.keys()).filter(|c| !codes.contains(*c)) {
        ctx.issues.error(
            file,
            ptr(&ptr(&p, "options"), code),
            format!("{code} is not one of the enforcement's codes (04.127)"),
        );
    }
    if t.options.as_ref().is_some_and(|o| !o.is_empty())
        && places.is_some_and(|at| at.iter().all(|c| c.options_at.is_none()))
    {
        ctx.issues.error(
            file,
            ptr(&p, "options"),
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

/// A `run` enforcement: its actions, file lists, `when`, and which files its `on_files` action gets (04.129).
pub(super) fn run_check(r: &wr::Run, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<RunCheck> {
    let file = here.file;
    let whole = judging(&r.whole, here, &p, ctx);
    let on_files = r.on_files.as_ref().and_then(|a| judging(a, here, &ptr(&p, "on_files"), ctx));
    let format_stdin = r.format_stdin.as_ref().and_then(|a| filter(a, here, &ptr(&p, "format_stdin"), ctx));
    let when_changed = patterns(r.when_changed.as_ref(), file, ptr(&p, "when_changed"), ctx);
    if let Some(e) = when_changed.entries().iter().find(|e| e.polarity() == Polarity::Exclude) {
        let written = e.written();
        ctx.issues.error(file, ptr(&p, "when_changed"), format!("{written}: when_changed excludes nothing (04.76)"));
    }
    let config_files = patterns(r.config_files.as_ref(), file, ptr(&p, "config_files"), ctx);
    let when = ctx.run(r.when.as_ref(), file, ptr(&p, "when"), Site::Enforcement);
    let timeout = match r.timeout.as_deref().map(|text| timeout(text).ok_or(text)).transpose() {
        Ok(timeout) => timeout,
        Err(text) => {
            let why = format!("{text} is no duration from 1s to 10m (04.76)");
            ctx.issues.error(file, ptr(&p, "timeout"), why);
            None
        }
    };
    let files_via = files_via(r.files_via.as_ref(), on_files.as_ref(), ptr(&p, "files_via"), file, ctx);
    Some(RunCheck {
        phase: r.phase,
        whole: whole?,
        on_files,
        format_stdin,
        when_changed,
        config_files,
        timeout,
        when,
        files_via,
        fail_on_warnings: r.fail_on_warnings.is_some(),
    })
}

/// The time a `run` may take, within what an enforcement may ask (04.76).
fn timeout(text: &str) -> Option<Duration> {
    duration::parse(text).filter(|d| (Duration::from_secs(1)..=Duration::from_secs(600)).contains(d))
}

/// A run's `files_via` (04.129): the data whose related-file rules map the changes (a file whose rules do not read is
/// reported with the data), or the tool itself, whose operation `on_files` then is.
fn files_via(
    via: Option<&wr::FilesVia>,
    on_files: Option<&Action>,
    p: String,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> FilesVia {
    match via {
        None => FilesVia::Changed,
        Some(wr::FilesVia::Data(d)) => {
            let Some(entry) = ctx.data_entry(&format!("{}.{RELATED_KEY}", d.data), file, ptr(&p, "data")) else {
                return FilesVia::Changed;
            };
            let name = entry.data().clone();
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
            if !matches!(on_files, Some(Action::Tool { .. })) {
                ctx.issues.error(file, p, "files_via: tool needs a tool's operation as on_files (04.129)");
            }
            FilesVia::Tool
        }
    }
}

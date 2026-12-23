//! A rule's enforcements by kind (spec 04): `ast-grep`, `grep`, `tool`, `keys` and `run`.

use std::time::Duration;

use serde_json::{Map, Value};

use super::rule::action;
use super::{Here, RELATED_KEY, SetupRef, patterns};
use crate::ids::{ActionId, EcosystemId, SetupId, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::condition::Site;
use crate::model::grep::{Grep, RecordSyntax, Records};
use crate::model::items::{Action, AstGrep, FilesVia, Need, RunCheck, Scope, ToolCheck};
use crate::model::keys::{KeyAssert, Keys};
use crate::model::support::Tool;
use crate::model::values::Pattern;
use crate::wire::rule as wr;

/// An `ast-grep` enforcement: its rule is compiled against the scope language's grammar once the grammars
/// load.
pub(super) fn ast_grep(a: &wr::AstGrep, p: String, here: &Here<'_>, scope: &Scope, ctx: &mut Ctx<'_>) -> AstGrep {
    let file = here.file;
    let mut rule_obj = Map::new();
    rule_obj.insert("rule".into(), Value::Object(a.rule.clone()));
    for (k, v) in [("constraints", &a.constraints), ("utils", &a.utils)] {
        if let Some(v) = v {
            rule_obj.insert(k.into(), Value::Object(v.clone()));
        }
    }
    match scope.language.as_ref().and_then(|l| here.env.grammars.get(l).cloned().flatten()) {
        Some(grammar) => ctx.ast_grep_checks.push(crate::load::AstGrepCheck {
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
        where_: a.where_.clone().unwrap_or_default().into_iter().collect(),
        needs,
        stand_in: a.stand_in.is_some(),
    }
}

/// A `grep` enforcement: its patterns compile (a table's once rendered); `records` reads its record syntax
/// from the data of that name.
pub(super) fn grep(g: &wr::Grep, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Grep {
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
            ctx.issues.error(file, pp, m.to_string());
        }
    }
    Grep {
        mode: g.mode.unwrap_or_default(),
        pattern: g.pattern.clone(),
        patterns: g.patterns.clone().unwrap_or_default(),
        ignore_case: g.ignore_case == Some(true),
        prose: g.prose.is_some(),
        table,
        records,
    }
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
pub(super) fn keys(k: &wr::Keys, p: String, file: &FileRef, setup_refs: &mut Vec<SetupRef>, ctx: &mut Ctx<'_>) -> Keys {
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
pub(super) fn run_check(r: &wr::Run, p: String, here: &Here<'_>, ctx: &mut Ctx<'_>) -> Option<RunCheck> {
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
            if !matches!(whole, Some(Action::Tool { .. })) {
                ctx.issues.error(file, p, "files_via: tool needs a tool operation (resolution 68)");
            }
            FilesVia::Tool
        }
    }
}

/// A `run` enforcement's timeout when it gives none (04, 08.6).
const DEFAULT_TIMEOUT_SECS: u32 = 300;

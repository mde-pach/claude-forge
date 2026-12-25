//! A rule's cross-field checks (spec 04): what one field allows depends on another, or on the tools and data the
//! rule names. Each check is one function, run on the rule's file once its parts are read.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::keypath::Segments;
use forge_core::template::Template;
use serde_json::{Map, Value};

use crate::ids::ToolId;
use crate::issues::{FileRef, Issues, ptr};
use crate::load::Ctx;
use crate::model::code::Builtin;
use crate::model::condition::{Condition, EvalTime, Run};
use crate::model::items::{BaseRef, PatternMode, Phase};
use crate::model::shell::ShellHole;
use crate::model::support::Tool;
use crate::source::TreeFile;
use crate::wire::Reader;
use crate::wire::files as wf;
use crate::wire::rule as wr;

/// The rule being checked: its file, its tools and its compiled `when`.
pub(crate) struct Subject<'a> {
    pub(crate) file: &'a FileRef,
    pub(crate) tools: &'a BTreeMap<ToolId, Tool>,
    pub(crate) when: &'a Condition<Run>,
}

/// Every cross-field check of a rule.
pub(crate) fn rule(w: &wr::RuleFile, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    one_per_kind(w, s.file, ctx);
    files_agree(w, s.file, ctx);
    for (i, e) in w.enforce.iter().enumerate() {
        let p = ptr("/enforce", i);
        match e {
            wr::Enforcement::AstGrep(a) => ast_grep(a, &ptr(&p, "ast-grep"), s.file, ctx),
            wr::Enforcement::Tool(t) => tool_settings(t, &ptr(&p, "tool"), s, ctx),
            wr::Enforcement::Run(r) => {
                let p = ptr(&p, "run");
                files_action(r, &p, s, ctx);
                let actions =
                    [("whole", Some(&r.whole)), ("files", r.files.as_ref()), ("format_stdin", r.format_stdin.as_ref())];
                for (field, action) in actions {
                    if let Some(a) = action {
                        served_ops(a, &ptr(&p, field), s, ctx);
                    }
                }
            }
            // compiled whole, with their checks (`items::{grep, files, settings}`)
            wr::Enforcement::Grep(_) | wr::Enforcement::Files(_) | wr::Enforcement::Settings(_) => {}
        }
    }
    if let Some(fix) = &w.fix {
        served_ops(&fix.apply, "/fix/apply", s, ctx);
    }
    branch_and_fix(w, s.file, ctx);
    reports(w, s.file, ctx);
    review(w, s.file, ctx);
    if w.unmet.is_some() && s.when.time() != EvalTime::Run {
        ctx.issues.error(
            s.file,
            "/unmet",
            "unmet is given only with a when evaluated at run time: a run atom or a machine fact (04.13)",
        );
    }
    tests(w, s, ctx);
}

/// 04.29, 04.41, 04.44: at most one `ast-grep`, one `grep`, and one `tool` enforcement per tool.
fn one_per_kind(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let count = |f: fn(&wr::Enforcement) -> bool| w.enforce.iter().filter(|e| f(e)).count();
    if count(|e| matches!(e, wr::Enforcement::AstGrep(_))) > 1 {
        ctx.issues.error(file, "/enforce", "a rule has at most one ast-grep enforcement (04.29)");
    }
    if count(|e| matches!(e, wr::Enforcement::Grep(_))) > 1 {
        ctx.issues.error(file, "/enforce", "a rule has at most one grep enforcement (04.41)");
    }
    let mut tools = BTreeSet::new();
    let named = w.enforce.iter().filter_map(|e| match e {
        wr::Enforcement::Tool(t) => Some(t.tool.as_str()),
        _ => None,
    });
    for twice in named.filter(|t| !tools.insert(*t)) {
        let m = format!("a rule has one tool enforcement per tool; {twice} has two (04.44)");
        ctx.issues.error(file, "/enforce", m);
    }
}

/// 04.65: a rule's `files` enforcements share one phase and one base, and `forbidden` mixes with no other form.
fn files_agree(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let files: Vec<&wf::Files> = w
        .enforce
        .iter()
        .filter_map(|e| match e {
            wr::Enforcement::Files(f) => Some(&**f),
            _ => None,
        })
        .collect();
    let phase_bases: BTreeSet<(Phase, bool)> =
        files.iter().map(|f| (f.phase.unwrap_or(Phase::Lint), f.base == Some(BaseRef::Branch))).collect();
    if phase_bases.len() > 1 {
        ctx.issues.error(file, "/enforce", "a rule's files enforcements share one phase and one base (04.65)");
    }
    let forbidden: BTreeSet<bool> = files.iter().map(|f| f.forbidden.is_some()).collect();
    if forbidden.len() > 1 {
        ctx.issues.error(
            file,
            "/enforce",
            "a rule's files enforcements do not mix forbidden with another form (04.65)",
        );
    }
}

/// 04.27: `where` takes no ratchet mode; `needs` needs `where`.
fn ast_grep(a: &wr::AstGrep, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    let has_where = a.where_.as_ref().is_some_and(|w| !w.is_empty());
    if has_where && matches!(a.mode, Some(PatternMode::NoIncrease | PatternMode::NoDecrease)) {
        ctx.issues.error(file, ptr(p, "where"), "where is refused with a ratchet mode (04.27)");
    }
    if !has_where && a.needs.as_ref().is_some_and(|n| !n.is_empty()) {
        ctx.issues.error(file, ptr(p, "needs"), "needs is given only with where (04.27)");
    }
}

/// 04.46: `settings` never writes where the tool's codes are switched on or given options.
fn tool_settings(t: &wr::ToolEnforcement, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let (Some(settings), Ok(id)) = (&t.settings, ToolId::parse(&t.tool)) else {
        return;
    };
    let Some(tool) = s.tools.get(&id) else { return };
    let mut leaves = Vec::new();
    leaf_paths(settings, &mut Vec::new(), &mut leaves);
    for leaf in leaves {
        let under = |k: &Segments| leaf.starts_with(k.segments()) || k.segments().starts_with(&leaf);
        if let Some(place) = tool.code_keys().into_iter().find(under) {
            ctx.issues.error(
                s.file,
                ptr(p, "settings"),
                format!("settings writes {place}, where {} codes are switched on or given options; use codes and options (04.46)", tool.id),
            );
        }
    }
}

fn leaf_paths(map: &Map<String, Value>, at: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    for (k, v) in map {
        at.push(k.clone());
        match v {
            Value::Object(inner) if !inner.is_empty() => leaf_paths(inner, at, out),
            _ => out.push(at.clone()),
        }
        at.pop();
    }
}

/// 04.69: a `files` action can receive files.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn files_action(r: &wr::Run, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let Some(action) = &r.files else { return };
    // `files_via: tool`: the tool selects the files itself.
    if matches!(r.files_via, Some(wr::FilesVia::Tool(_))) {
        return;
    }
    let receives = match action {
        wr::Action::Function(_) | wr::Action::Extension(_) => true,
        wr::Action::Shell(sh) => {
            Template::<ShellHole>::parse(&sh.shell).is_ok_and(|t| t.holes().any(|h| *h == ShellHole::Files))
        }
        wr::Action::Tool(t) => {
            let decl = ToolId::parse(&t.tool)
                .ok()
                .and_then(|id| s.tools.get(&id))
                .and_then(|tool| tool.operations.iter().find(|(n, _)| n.as_str() == t.op));
            // An undeclared operation is reported where it is named.
            decl.is_none_or(|(_, op)| op.reads_files())
        }
    };
    if !receives {
        ctx.issues.error(
            s.file,
            ptr(p, "files"),
            "a files action receives files: an operation taking files, a function or extension, or a shell holding {files} (04.69)",
        );
    }
}

/// 06.155: an operation a server answers is given no option, which no server request carries (a path selects files).
fn served_ops(action: &wr::Action, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let wr::Action::Tool(t) = action else { return };
    let tool = ToolId::parse(&t.tool).ok().and_then(|id| s.tools.get(&id));
    if !tool.is_some_and(|tool| tool.is_served(&t.op)) {
        return;
    }
    for (i, arg) in t.args.iter().flatten().enumerate().filter(|(_, a)| a.starts_with('-')) {
        ctx.issues.error(
            s.file,
            ptr(&ptr(p, "args"), i),
            format!("{} {} is answered by its server, which takes no option ({arg}): a setting is the tool's configuration (06.155)", t.tool, t.op),
        );
    }
}

/// 04.77: `base: branch` takes no rule `fix`.
fn branch_and_fix(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let branch = w.enforce.iter().any(|e| matches!(e, wr::Enforcement::Files(f) if f.base == Some(BaseRef::Branch)));
    if branch && w.fix.is_some() {
        ctx.issues.error(file, "/fix", "a rule with a base: branch enforcement has no fix (04.77)");
    }
}

/// 04.81: `reports: true` needs a `lint` run enforcement with a `files` action.
fn reports(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    if w.fix.as_ref().is_none_or(|f| f.reports.is_none()) {
        return;
    }
    let lint_files = w
        .enforce
        .iter()
        .any(|e| matches!(e, wr::Enforcement::Run(r) if matches!(r.phase, Phase::Lint) && r.files.is_some()));
    if !lint_files {
        ctx.issues.error(file, "/fix/reports", "reports needs a lint run enforcement with a files action (04.81)");
    }
}

/// 04.20: a rule's `review` needs a `run` action that is an engine function a review rests on (`test-edits`).
fn review(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    if w.review.is_none() {
        return;
    }
    let reviews = |a: Option<&wr::Action>| match a {
        Some(wr::Action::Function(f)) => ctx
            .builtin(&f.function, true)
            .is_some_and(|b| matches!(b.builtin(), Builtin::Function { review: true, .. })),
        _ => false,
    };
    let found = w
        .enforce
        .iter()
        .any(|e| matches!(e, wr::Enforcement::Run(r) if reviews(Some(&r.whole)) || reviews(r.files.as_ref())));
    if !found {
        ctx.issues.error(
            file,
            "/review",
            "review is accepted on a rule only with a run action that is the function test-edits (04.20)",
        );
    }
}

/// 04.82: tests with a `match` case, unless every enforcement is a `tool` enforcement without `settings`, or the
/// rule's `when` reads this machine.
fn tests(w: &wr::RuleFile, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let tool_only = !w.enforce.is_empty()
        && w.enforce
            .iter()
            .all(|e| matches!(e, wr::Enforcement::Tool(t) if t.settings.as_ref().is_none_or(Map::is_empty)));
    if tool_only || s.when.time() == EvalTime::Run {
        return;
    }
    match &w.tests {
        None => ctx.issues.error(s.file, "", "a rule has tests with at least one match case (04.82)"),
        Some(t) if t.match_.as_ref().is_none_or(Vec::is_empty) => {
            ctx.issues.error(s.file, "/tests", "a rule's tests have at least one match case (04.82)");
        }
        Some(_) => {}
    }
}

/// 06.158: an item that talks about a tool of its pack without running it names it. The tools whose id `text` holds
/// as a word (any case) that `named` lacks, of those held by `pack` or a pack above it whose release a project's
/// dependencies give (`projects_package` and `releases`: the tools whose span can set an item aside).
pub(crate) fn unnamed_tools<'t>(
    text: &str,
    named: &[&ToolId],
    pack: Option<&crate::ids::PackId>,
    tools: &'t BTreeMap<ToolId, Tool>,
) -> Vec<&'t ToolId> {
    let Some(pack) = pack.map(|p| format!("{p}/")) else { return Vec::new() };
    let of_pack = |t: &Tool| t.provenance.owner.pack().is_some_and(|tp| pack.starts_with(&format!("{tp}/")));
    let lower = text.to_lowercase();
    let word = |id: &str| {
        let edge = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_'));
        lower
            .match_indices(id)
            .any(|(at, _)| edge(lower[..at].chars().next_back()) && edge(lower[at + id.len()..].chars().next()))
    };
    tools
        .values()
        .filter(|t| t.projects_package().is_some() && t.releases.is_some() && of_pack(t))
        .filter(|t| !named.contains(&&t.id) && word(t.id.as_str()))
        .map(|t| &t.id)
        .collect()
}

/// The issue of an item that names `missing` in its text without naming them in `tools` (06.158).
pub(crate) fn unnamed_issue(missing: &[&ToolId]) -> String {
    let list: Vec<&str> = missing.iter().map(|t| t.as_str()).collect();
    format!(
        "it talks about {}: it names them in `tools`, so the tools' version spans apply to it (06.158)",
        list.join(", ")
    )
}

/// A name a pack's text gives `claude-forge use` (05.109), and where.
pub(crate) struct Used {
    file: FileRef,
    pointer: String,
    name: String,
}

/// The names the packs' texts give `claude-forge use`: those of the YAML files `reader` checks, but a test case's files
/// (the case's, not the pack's texts), and the setups' `templates`, whole.
pub(crate) fn used_names(reader: &Reader, templates: &[&TreeFile]) -> Vec<Used> {
    let mut used = Vec::new();
    for t in templates.iter().filter(|t| !reader.trusts(&t.file)) {
        names_in_text(&String::from_utf8_lossy(t.content.as_bytes()), &mut |name| {
            used.push(Used { file: t.file.clone(), pointer: String::new(), name: name.to_owned() });
        });
    }
    for (file, value) in reader.checked().filter(|(file, _)| !templates.iter().any(|t| t.file == **file)) {
        let Value::Object(fields) = value else { continue };
        for (key, field) in fields.iter().filter(|(k, _)| *k != "tests") {
            names_in(field, &ptr("", key), &mut |pointer, name| {
                used.push(Used { file: file.clone(), pointer: pointer.to_owned(), name: name.to_owned() });
            });
        }
    }
    used
}

fn names_in(value: &Value, at: &str, found: &mut dyn FnMut(&str, &str)) {
    match value {
        Value::String(text) => names_in_text(text, &mut |name| found(at, name)),
        Value::Array(items) => items.iter().enumerate().for_each(|(i, v)| names_in(v, &ptr(at, i), found)),
        Value::Object(fields) => fields.iter().for_each(|(k, v)| names_in(v, &ptr(at, k), found)),
        _ => {}
    }
}

fn names_in_text(text: &str, found: &mut dyn FnMut(&str)) {
    for after in text.split(&forge_core::use_command("")).skip(1) {
        let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || "/_-".contains(c))).unwrap_or(after.len());
        // a placeholder (`<name>`) names nothing
        if end > 0 {
            found(&after[..end]);
        }
    }
}

/// 05.109: each name a text gives `claude-forge use` is the whole id of one of `usable`, the capabilities and
/// catalogues loaded.
pub(crate) fn check_used(used: &[Used], usable: &BTreeSet<String>, issues: &mut Issues) {
    for u in used.iter().filter(|u| !usable.contains(&u.name)) {
        let meant = usable.iter().find(|id| id.rsplit('/').next() == Some(&u.name));
        let meant = meant.map(|id| format!("; it is {id}")).unwrap_or_default();
        let m = format!("{} is not the whole id of a capability or catalogue{meant} (05.109)", u.name);
        issues.error(&u.file, u.pointer.clone(), m);
    }
}

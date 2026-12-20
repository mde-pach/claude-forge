//! A rule's cross-field checks (spec 04): what one field allows depends on another, or on the tools and data the
//! rule names. Each check is one function, run on the rule's file once its parts are read.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::keypath::Segments;
use serde_json::{Map, Value};

use crate::ids::{DataName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::code::Builtin;
use crate::model::condition::{Condition, EvalTime, Run};
use crate::model::files::{FilesCheck, FilesForm};
use crate::model::items::{BaseRef, PatternMode, Phase};
use crate::model::support::{OpFiles, Tool};
use crate::model::values::{DataFormat, placeholders};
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
            wr::Enforcement::Grep(g) => grep(g, &ptr(&p, "grep"), s.file, ctx),
            wr::Enforcement::Tool(t) => tool_settings(t, &ptr(&p, "tool"), s, ctx),
            wr::Enforcement::Keys(k) => keys_formats(k, &ptr(&p, "keys"), s.file, ctx),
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
            wr::Enforcement::Files(f) => {
                let p = ptr(&p, "files");
                companion(f, &p, s.file, ctx);
                for (at, patterns) in f.patterns() {
                    if let Err(e) = crate::load::globs::loaded(patterns, &ctx.names.roles) {
                        ctx.issues.error(s.file, format!("{p}{at}"), e);
                    }
                }
            }
        }
    }
    if let Some(fix) = &w.fix {
        served_ops(&fix.apply, "/fix/apply", s, ctx);
    }
    branch_and_fix(w, s.file, ctx);
    reports(w, s.file, ctx);
    review(w, s.file, ctx);
    if w.unmet.is_some() && s.when.time() != EvalTime::Run {
        ctx.issues.error(s.file, "/unmet", "unmet is given only with a when that reads a machine fact (04.13)");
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
    let files: Vec<&FilesCheck> = w
        .enforce
        .iter()
        .filter_map(|e| match e {
            wr::Enforcement::Files(f) => Some(f),
            _ => None,
        })
        .collect();
    let phase_bases: BTreeSet<(Phase, bool)> = files.iter().map(|f| (f.phase, f.base == BaseRef::Branch)).collect();
    if phase_bases.len() > 1 {
        ctx.issues.error(file, "/enforce", "a rule's files enforcements share one phase and one base (04.65)");
    }
    let forbidden: BTreeSet<bool> = files.iter().map(|f| matches!(f.form, FilesForm::Forbidden(_))).collect();
    if forbidden.len() > 1 {
        ctx.issues.error(
            file,
            "/enforce",
            "a rule's files enforcements do not mix forbidden with another form (04.65)",
        );
    }
}

/// 04.59: a companion's `first` templates take only `{file}` and `{dir}`.
fn companion(f: &FilesCheck, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    let FilesForm::Pair(pair) = &f.form else {
        return;
    };
    let Some(c) = &pair.companion else {
        return;
    };
    let p = format!("{p}/pair/companion");
    for (i, text) in c.first.iter().enumerate() {
        for name in placeholders(text).into_iter().filter(|n| !["file", "dir"].contains(n)) {
            ctx.issues.error(
                file,
                format!("{p}/first/{i}"),
                format!("{{{name}}}: a companion template takes only {{file}} and {{dir}} (04.59)"),
            );
        }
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

/// 04.33, 04.37, 04.41: a grep's shape, and its table's references.
fn grep(g: &wr::Grep, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    if g.pattern.is_some() && g.patterns.is_some() {
        ctx.issues.error(file, p, "a grep gives pattern or patterns, not both (04.41)");
    }
    if g.table.is_some() && g.records.is_some() {
        ctx.issues.error(file, p, "a grep gives table or records, not both (04.33)");
    }
    let Some(table) = g.table.as_deref() else {
        return;
    };
    let fields: Option<BTreeSet<String>> = DataName::parse(table)
        .ok()
        .and_then(|n| ctx.names.data.get(&n))
        .map(|entries| entries.values().filter_map(Value::as_object).flat_map(|o| o.keys().cloned()).collect());
    if let Some(name) = g.pattern.as_deref().and_then(|pattern| fields_named(pattern).first().copied()) {
        ctx.issues.error(
            file,
            ptr(p, "pattern"),
            format!("{{{name}}}: a pattern without rows names no placeholder (04.37)"),
        );
    }
    let unknown = |name: &str| name != "key" && fields.as_ref().is_some_and(|f| !f.contains(name));
    let named = g.patterns.iter().flatten().enumerate();
    for (j, entry, name) in named.flat_map(|(j, e)| fields_named(&e.pattern).into_iter().map(move |n| (j, e, n))) {
        let message = match entry.rows {
            None => format!("{{{name}}}: an entry without rows names no placeholder (04.37)"),
            Some(_) if unknown(name) => format!("{{{name}}}: no record of {table} has the field {name} (04.37)"),
            Some(_) => continue,
        };
        ctx.issues.error(file, format!("{p}/patterns/{j}/pattern"), message);
    }
}

/// The placeholders of a table pattern: a regex quantifier (`{6}`, `{2,}`) is none.
fn fields_named(pattern: &str) -> Vec<&str> {
    placeholders(pattern).into_iter().filter(|n| !n.chars().all(|c| c.is_ascii_digit() || c == ',')).collect()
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

/// 03.59: each `keys` place has a format: its own, else the `config-formats` data's for its name, else for its
/// extension.
fn keys_formats(k: &wr::Keys, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    let formats = &ctx.engine.config_formats;
    let format_of = |place: &str| {
        let name = place.rsplit('/').next().unwrap_or(place);
        let ext = name.rsplit_once('.').map(|(_, ext)| format!("*.{ext}"));
        formats.get(name).or_else(|| ext.and_then(|e| formats.get(&e))).copied()
    };
    for (j, f) in k.files.iter().flatten().enumerate() {
        let Some(format) = f.format.or_else(|| format_of(f.file.as_str())) else {
            let m = format!(
                "{} has no format: give format, or a config-formats entry for its name or extension (03.59)",
                f.file
            );
            ctx.issues.error(file, format!("{p}/files/{j}"), m);
            continue;
        };
        // 04.50: an INI file's section is one name.
        if format == DataFormat::Ini && f.table.as_ref().is_some_and(|t| t.segments().len() > 1) {
            let table = f.table.as_ref().map(ToString::to_string).unwrap_or_default();
            let m = format!("{} is an INI file: its table is one section's name, not {table} (04.50)", f.file);
            ctx.issues.error(file, format!("{p}/files/{j}/table"), m);
        }
    }
}

/// 04.69: a `files` action can receive files.
fn files_action(r: &wr::Run, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let Some(action) = &r.files else { return };
    // `files_via: tool`: the tool selects the files itself (resolution 68).
    if matches!(r.files_via, Some(wr::FilesVia::Tool(_))) {
        return;
    }
    let receives = match action {
        wr::Action::Function(_) | wr::Action::Extension(_) => true,
        wr::Action::Shell(sh) => placeholders(&sh.shell).contains(&"files"),
        wr::Action::Tool(t) => {
            let decl = ToolId::parse(&t.tool)
                .ok()
                .and_then(|id| s.tools.get(&id))
                .and_then(|tool| tool.operations.iter().find(|(n, _)| n.as_str() == t.op));
            // An undeclared operation is reported where it is named.
            decl.is_none_or(|(_, op)| op.files != OpFiles::None)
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

/// 06.155: an operation a server answers is given no option, which no server request carries (a path selects files),
/// and a shell command names none: it would paste a command line, which never asks the server (06.51).
fn served_ops(action: &wr::Action, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let served = |tool: &str, op: &str| {
        ToolId::parse(tool)
            .ok()
            .and_then(|id| s.tools.get(&id))
            .and_then(|t| t.operations.iter().find(|(n, _)| n.as_str() == op))
            .is_some_and(|(_, o)| o.served.is_some())
    };
    match action {
        wr::Action::Tool(t) if served(&t.tool, &t.op) => {
            for (i, arg) in t.args.iter().flatten().enumerate().filter(|(_, a)| a.starts_with('-')) {
                ctx.issues.error(
                    s.file,
                    ptr(&ptr(p, "args"), i),
                    format!("{} {} is answered by its server, which takes no option ({arg}): a setting is the tool's configuration (06.155)", t.tool, t.op),
                );
            }
        }
        wr::Action::Shell(sh) => {
            for named in placeholders(&sh.shell).into_iter().filter_map(|n| n.strip_prefix("op:")) {
                if named.split_once('/').is_some_and(|(tool, op)| served(tool, op)) {
                    ctx.issues.error(
                        s.file,
                        ptr(p, "shell"),
                        format!("{{op:{named}}} is answered by its server, which a shell command cannot ask: run it as a tool action (06.51)"),
                    );
                }
            }
        }
        wr::Action::Tool(_) | wr::Action::Function(_) | wr::Action::Extension(_) => {}
    }
}

/// 04.77: `base: branch` takes no rule `fix`.
fn branch_and_fix(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let branch = w.enforce.iter().any(|e| matches!(e, wr::Enforcement::Files(f) if f.base == BaseRef::Branch));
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
        Some(wr::Action::Function(f)) => {
            ctx.builtin(&f.function, true).is_some_and(|b| b.builtin() == Builtin::Function { review: true })
        }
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
/// rule's `when` reads a machine fact.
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
/// dependencies give (`packages` and `versions`: the tools whose span can set an item aside).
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
        .filter(|t| !t.packages.is_empty() && t.versions.is_some() && of_pack(t))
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

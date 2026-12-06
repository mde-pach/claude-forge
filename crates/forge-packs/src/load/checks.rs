//! A rule's cross-field checks (spec 04): what one field allows depends on another, or on the tools and data the
//! rule names. Each check is one function, run on the rule's file once its parts are read.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::ids::{DataName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::Ctx;
use crate::model::condition::{Condition, EvalTime, Run};
use crate::model::items::EngineFunction;
use crate::model::support::{OpFiles, Tool};
use crate::model::values::placeholders;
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
                if matches!(r.base, Some(wr::Base::Branch)) && r.format_stdin.is_some() {
                    ctx.issues.error(s.file, ptr(&p, "format_stdin"), "base: branch takes no format_stdin (04.77)");
                }
            }
            wr::Enforcement::Files(f) => companion(f, &ptr(&p, "files"), s.file, ctx),
        }
    }
    for (pointer, a) in shell_actions(w) {
        driven_tool_run(a, &pointer, s, ctx);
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
    for e in &w.enforce {
        if let wr::Enforcement::Tool(t) = e
            && !tools.insert(t.tool.as_str())
        {
            ctx.issues.error(
                file,
                "/enforce",
                format!("a rule has one tool enforcement per tool; {} has two (04.44)", t.tool),
            );
        }
    }
}

/// 04.65: a rule's `files` enforcements share one phase and one base, and `forbidden` mixes with no other form.
fn files_agree(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let files: Vec<&wr::Files> =
        w.enforce.iter().filter_map(|e| if let wr::Enforcement::Files(f) = e { Some(f) } else { None }).collect();
    let phases: BTreeSet<String> = files.iter().map(|f| format!("{:?}", f.phase.unwrap_or(wr::Phase::Lint))).collect();
    let bases: BTreeSet<bool> = files.iter().map(|f| matches!(f.base, Some(wr::Base::Branch))).collect();
    if phases.len() > 1 || bases.len() > 1 {
        ctx.issues.error(file, "/enforce", "a rule's files enforcements share one phase and one base (04.65)");
    }
    let forbidden = files.iter().filter(|f| f.forbidden.is_some()).count();
    if forbidden > 0 && forbidden < files.len() {
        ctx.issues.error(
            file,
            "/enforce",
            "a rule's files enforcements do not mix forbidden with another form (04.65)",
        );
    }
}

/// 04.59: a companion's `first` templates take only `{file}` and `{dir}`.
fn companion(f: &wr::Files, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    let Some(c) = f.pair.as_ref().and_then(|pair| pair.companion.as_ref()) else {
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
    if has_where && matches!(a.mode, Some(wr::Mode::NoIncrease | wr::Mode::NoDecrease)) {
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
        .and_then(|n| ctx.data.get(&n))
        .map(|entries| entries.values().filter_map(Value::as_object).flat_map(|o| o.keys().cloned()).collect());
    if let Some(pattern) = &g.pattern
        && let Some(name) = fields_named(pattern).first()
    {
        ctx.issues.error(
            file,
            ptr(p, "pattern"),
            format!("{{{name}}}: a pattern without rows names no placeholder (04.37)"),
        );
    }
    for (j, entry) in g.patterns.iter().flatten().enumerate() {
        let at = format!("{p}/patterns/{j}/pattern");
        for name in fields_named(&entry.pattern) {
            if entry.rows.is_none() {
                ctx.issues.error(
                    file,
                    at.clone(),
                    format!("{{{name}}}: an entry without rows names no placeholder (04.37)"),
                );
            } else if name != "key" && fields.as_ref().is_some_and(|f| !f.contains(name)) {
                ctx.issues.error(
                    file,
                    at.clone(),
                    format!("{{{name}}}: no record of {table} has the field {name} (04.37)"),
                );
            }
        }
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
        if let Some(place) = tool.code_keys.iter().find(|k| leaf.starts_with(k) || k.starts_with(&leaf)) {
            ctx.issues.error(
                s.file,
                ptr(p, "settings"),
                format!("settings writes {}, where {} codes are switched on or given options; use codes and options (04.46)", place.join("."), tool.id),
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
    let formats = DataName::parse(CONFIG_FORMATS).ok().and_then(|n| ctx.data.get(&n)).cloned().unwrap_or_default();
    let known = |place: &str| {
        let name = place.rsplit('/').next().unwrap_or(place);
        formats.contains_key(name)
            || name.rsplit_once('.').is_some_and(|(_, ext)| formats.contains_key(&format!("*.{ext}")))
    };
    for (j, f) in k.files.iter().flatten().enumerate() {
        if f.format.is_none() && !known(&f.file) {
            ctx.issues.error(
                file,
                format!("{p}/files/{j}"),
                format!(
                    "{} has no format: give format, or a config-formats entry for its name or extension (03.59)",
                    f.file
                ),
            );
        }
    }
}

/// The engine data naming each config file's format (03.59).
const CONFIG_FORMATS: &str = "config-formats";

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

/// The rule's shell actions, with their pointers.
fn shell_actions(w: &wr::RuleFile) -> Vec<(String, &wr::ShellAction)> {
    let mut all: Vec<(String, Option<&wr::Action>)> = Vec::new();
    for (i, e) in w.enforce.iter().enumerate() {
        if let wr::Enforcement::Run(r) = e {
            let p = format!("/enforce/{i}/run");
            all.push((ptr(&p, "whole"), Some(&r.whole)));
            all.push((ptr(&p, "files"), r.files.as_ref()));
            all.push((ptr(&p, "format_stdin"), r.format_stdin.as_ref()));
        }
    }
    if let Some(fx) = &w.fix {
        all.push(("/fix/apply".into(), Some(&fx.apply)));
        all.push(("/fix/check".into(), fx.check.as_ref()));
    }
    all.into_iter()
        .filter_map(|(p, a)| if let Some(wr::Action::Shell(sh)) = a { Some((p, sh)) } else { None })
        .collect()
}

/// 04.75: a shell never runs a driven tool (one with `versions`) directly; it calls the tool's operation, or names it
/// in `tools`. Text in single quotes is data. A bundled rule is judged against bundled tools only (R0 resolution 202):
/// a project pack's tool never refuses a bundled rule.
fn driven_tool_run(a: &wr::ShellAction, p: &str, s: &Subject<'_>, ctx: &mut Ctx<'_>) {
    let listed: BTreeSet<&str> = a.tools.iter().flatten().map(String::as_str).collect();
    for words in simple_commands(&a.shell) {
        let mut rest = words.iter().skip_while(|w| is_assignment(w));
        let Some(command) = rest.next() else { continue };
        let Some(tool) = ToolId::parse(command).ok().and_then(|id| s.tools.get(&id)) else {
            continue;
        };
        let foreign = s.file.origin() == Origin::Bundled && tool.provenance.file.origin() != Origin::Bundled;
        if foreign || tool.versions.is_none() || listed.contains(command.as_str()) {
            continue;
        }
        let direct = tool.launch.get("direct").and_then(|d| d.get("subcommands")).and_then(Value::as_array);
        let counts =
            direct.is_none_or(|subs| rest.next().is_some_and(|sub| subs.iter().any(|x| x.as_str() == Some(sub))));
        if counts {
            ctx.issues.error(
                s.file,
                p,
                format!("invalid rule: run {command} as an operation call ({{tool: {command}, op: …}})"),
            );
        }
    }
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=')
        .is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// The words of each simple command of a shell line, at the level a command position is found: commands are split
/// at `;`, `&`, `|`, newlines and parentheses; a single-quoted text is one word of data, a double-quoted one is a
/// word part.
fn simple_commands(line: &str) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars().peekable();
    let end_word = |word: &mut String, in_word: &mut bool, words: &mut Vec<String>| {
        if *in_word {
            words.push(std::mem::take(word));
            *in_word = false;
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                for x in chars.by_ref() {
                    if x == '\'' {
                        break;
                    }
                    word.push(x);
                }
            }
            '"' => {
                in_word = true;
                while let Some(x) = chars.next() {
                    match x {
                        '"' => break,
                        '\\' => word.extend(chars.next()),
                        _ => word.push(x),
                    }
                }
            }
            '\\' => {
                in_word = true;
                word.extend(chars.next());
            }
            ' ' | '\t' => end_word(&mut word, &mut in_word, &mut words),
            ';' | '&' | '|' | '\n' | '(' | ')' | '`' => {
                end_word(&mut word, &mut in_word, &mut words);
                commands.push(std::mem::take(&mut words));
            }
            '$' if chars.peek() == Some(&'(') => {
                chars.next();
                end_word(&mut word, &mut in_word, &mut words);
                commands.push(std::mem::take(&mut words));
            }
            _ => {
                in_word = true;
                word.push(c);
            }
        }
    }
    end_word(&mut word, &mut in_word, &mut words);
    commands.push(words);
    commands.retain(|c| !c.is_empty());
    commands
}

/// 04.77: `base: branch` takes no rule `fix`.
fn branch_and_fix(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let branch = w.enforce.iter().any(|e| match e {
        wr::Enforcement::Run(r) => matches!(r.base, Some(wr::Base::Branch)),
        wr::Enforcement::Files(f) => matches!(f.base, Some(wr::Base::Branch)),
        _ => false,
    });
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
        .any(|e| matches!(e, wr::Enforcement::Run(r) if matches!(r.phase, wr::Phase::Lint) && r.files.is_some()));
    if !lint_files {
        ctx.issues.error(file, "/fix/reports", "reports needs a lint run enforcement with a files action (04.81)");
    }
}

/// 04.20: a rule's `review` needs a `run` action that is the engine function `test-edits`.
fn review(w: &wr::RuleFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    if w.review.is_none() {
        return;
    }
    let is_test_edits = |a: Option<&wr::Action>| matches!(a, Some(wr::Action::Function(f)) if f.function == EngineFunction::TestEdits.as_str());
    let found = w.enforce.iter().any(
        |e| matches!(e, wr::Enforcement::Run(r) if is_test_edits(Some(&r.whole)) || is_test_edits(r.files.as_ref())),
    );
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

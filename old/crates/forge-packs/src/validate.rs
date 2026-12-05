//! What loading checks beyond the JSON Schemas: each target kind's `validate`
//! (`src/targets/*.ts`) and the rule's file roles.

use std::sync::LazyLock;

use regex::Regex;

use crate::ecosystem::FactValues;
use crate::model::{
    Capability, CheckTarget, Decision, GuardCheck, Level, Mode, OneOrMany, Pack, PermissionVia,
    Role, RoleSource, RoleValue, Rule, Stage, Target, WhereCondition,
};
use crate::roles::{self, RoleDefs};

fn escape_tool(tool: &str) -> String {
    tool.replace('.', r"\.").replace('-', r"\-")
}

/// `directPattern`: a check command that runs the adapted tool directly.
/// A JavaScript pattern of the adapters' as the `regex` crate reads it: `\b` is ASCII, as in
/// JavaScript, and the trailing lookahead `(?=…)` (which `regex` lacks) becomes a group,
/// which changes what is matched but not whether something is.
fn js_pattern(src: &str) -> String {
    let src = src.replace(r"\b", r"(?-u:\b)");
    match src.rfind("(?=") {
        Some(i) if src.ends_with(')') => format!("{}(?:{}", &src[..i], &src[i + 3..]),
        _ => src,
    }
}

/// The tool adapters (§16) a check command must ask through `forge_do <tool> <operation>`, with
/// the pattern that recognises a direct run (the adapter's `direct`, else its name): the
/// built-in packs' adapters that have operations.
static DIRECT: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    crate::adapter::builtin_index()
        .iter()
        .filter(|a| a.adapted)
        .map(|a| {
            let tool = a.tool;
            let src = a.direct.map_or_else(
                || format!(r"(^|[\s;&|(`!]|\$\(){}(?=$|[\s;&|)`])", escape_tool(tool)),
                str::to_string,
            );
            (
                tool,
                Regex::new(&format!("(?m){}", js_pattern(&src))).expect("adapter regex"),
            )
        })
        .collect()
});

/// Project tools whose name has a "-": no shell function wraps them.
static DASHED: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    crate::adapter::builtin_index()
        .iter()
        .filter(|a| a.runner == "project" && a.tool.contains('-'))
        .map(|a| a.tool)
        .map(|tool| {
            (
                tool,
                Regex::new(&js_pattern(&format!(
                    r"(^|[\s;&|(`]|\$\()({})(?=$|[\s;&|)`])",
                    escape_tool(tool)
                )))
                .expect("tool regex"),
            )
        })
        .collect()
});
static SINGLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new("'[^']*'").expect("regex"));
static FORGE_DO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)forge_do\s+[a-z][a-z0-9-]*").expect("regex"));
static WRAPPED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)forge_(exec_tool|do)\s+$").expect("regex"));

/// `directDashedTools`: dashed project tools a command runs directly, not through `forge_exec_tool`.
fn direct_dashed_tools(cmd: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (tool, re) in DASHED.iter() {
        let mut at = 0;
        // every occurrence (the lookahead's stand-in consumes a character the next may start with)
        while let Some(c) = re.captures_at(cmd, at) {
            let (lead, name) = (
                c.get(1).map_or(0, |g| g.end()),
                c.get(2).expect("tool group"),
            );
            if !WRAPPED.is_match(&cmd[..lead]) && !out.contains(tool) {
                out.push(*tool);
            }
            at = name.end();
        }
    }
    out
}

/// The named facts `when.facts` and `detect.facts_any` may use, with their values: the facts
/// the ecosystem data declares (§5.4, [`crate::ecosystem`]). The built-in packs are checked
/// against the built-in data; local packs, once loaded, against the repository's.
pub fn builtin_facts() -> &'static FactValues {
    static FACTS: std::sync::LazyLock<FactValues> =
        std::sync::LazyLock::new(|| crate::ecosystem::builtin().fact_values());
    &FACTS
}

fn check_facts<'a>(
    facts: impl IntoIterator<Item = (&'a String, &'a OneOrMany<String>)>,
    vocab: &FactValues,
) -> Result<(), String> {
    for (name, want) in facts {
        let Some(values) = vocab.get(name) else {
            let known: Vec<&str> = vocab.keys().map(String::as_str).collect();
            return Err(format!(
                "unknown fact {name:?} (known: {})",
                known.join(", ")
            ));
        };
        if let Some(v) = want.as_slice().iter().find(|v| !values.contains(v)) {
            return Err(format!(
                "fact {name} has no value {v:?} (its values: {})",
                values.join(", ")
            ));
        }
    }
    Ok(())
}

/// Checks a pack.yaml beyond its schema; its facts against `vocab` (None: checked later).
pub fn validate_pack(pack: &Pack, vocab: Option<&FactValues>) -> Result<(), String> {
    if pack.level == Level::User && pack.detect.is_some() {
        return Err("invalid pack: a user-level pack has no detect".into());
    }
    if let Some(vocab) = vocab {
        pack_facts(pack, vocab)?;
    }
    // items may share an id (one text under alternative conditions: the first that holds is
    // rendered), but then they share the text too
    for (i, item) in pack.context.iter().enumerate() {
        if let Some(id) = &item.id
            && pack.context[..i]
                .iter()
                .any(|o| o.id.as_ref() == Some(id) && o.text != item.text)
        {
            return Err(format!(
                "invalid pack: /context/{i}: id {id:?} names another text already"
            ));
        }
    }
    Ok(())
}

/// A fact a target or a command names (`fact: python.pm`) is one of `vocab`'s, and the values
/// given are its values.
fn named_fact(name: &str, values: &[String], vocab: &FactValues) -> Result<(), String> {
    let one = (name.to_owned(), OneOrMany::Many(values.to_vec()));
    check_facts(std::iter::once((&one.0, &one.1)), vocab)
}

/// The facts an adapter's commands name (§9.7: `managed_by`, `manager`, `declared`) are
/// declared, with their values.
pub fn adapter_facts(a: &crate::adapter::Adapter, vocab: &FactValues) -> Result<(), String> {
    for (name, cli) in &a.commands {
        let mut named: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(f) = &cli.managed_by {
            named.push((f.clone(), Vec::new()));
        }
        if let Some(m) = &cli.manager {
            let values = if m.values.is_empty() {
                vec![name.clone()]
            } else {
                m.values.clone()
            };
            named.push((m.fact.clone(), values));
        }
        for d in &cli.declared {
            named.push((d.fact.clone(), d.values.clone()));
        }
        for (f, values) in named {
            named_fact(&f, &values, vocab).map_err(|e| format!("commands: {name}: {e}"))?;
        }
    }
    Ok(())
}

/// A rule's guard `fact` (the package-manager check's) is one of `vocab`'s, and its
/// `when.facts` name facts of `vocab` and their values.
/// The ecosystem ids a pack, rule or capability names (its `ecosystem:` fields and
/// `library_any`), found in its JSON form.
fn named_ecosystems(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m {
                match (k.as_str(), x) {
                    ("ecosystem", serde_json::Value::String(e)) => out.push(e.clone()),
                    ("library_any", serde_json::Value::Array(a)) => {
                        out.extend(a.iter().filter_map(|e| e.as_str().map(str::to_string)));
                    }
                    _ => named_ecosystems(x, out),
                }
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| named_ecosystems(x, out)),
        _ => {}
    }
}

/// Every ecosystem `item` names is one `ids` declares (§5.3).
pub fn ecosystems_declared<T: serde::Serialize>(item: &T, ids: &[&str]) -> Result<(), String> {
    let mut named = Vec::new();
    named_ecosystems(&serde_json::to_value(item).unwrap_or_default(), &mut named);
    match named.iter().find(|e| !ids.contains(&e.as_str())) {
        Some(e) => Err(format!(
            "ecosystem {e} is not one the ecosystem data declares ({})",
            ids.join(", ")
        )),
        None => Ok(()),
    }
}

pub fn rule_facts(rule: &Rule, vocab: &FactValues) -> Result<(), String> {
    if let Some(w) = &rule.when {
        check_facts(&w.facts, vocab).map_err(|e| format!("invalid rule: when: {e}"))?;
    }
    for t in &rule.enforce {
        if let Target::Guard(g) = t
            && let Some(f) = &g.fact
        {
            named_fact(f, &[], vocab).map_err(|e| format!("invalid rule: fact: {e}"))?;
        }
    }
    Ok(())
}

/// A pack's facts (`detect.facts_any`, its context items' `when.facts`, its rules' guard
/// `fact`) name facts of `vocab` and their values.
pub fn pack_facts(pack: &Pack, vocab: &FactValues) -> Result<(), String> {
    for r in &pack.rules {
        rule_facts(r, vocab).map_err(|e| format!("{}: {e}", r.id))?;
    }
    if let Some(f) = pack.detect.as_ref().and_then(|d| d.facts_any.as_ref()) {
        check_facts(f, vocab).map_err(|e| format!("invalid pack: detect.facts_any: {e}"))?;
    }
    for (i, item) in pack.context.iter().enumerate() {
        if let Some(w) = &item.when {
            check_facts(&w.facts, vocab)
                .map_err(|e| format!("invalid pack: /context/{i}/when: {e}"))?;
        }
    }
    for o in &pack.offers {
        let whens = o
            .when
            .iter()
            .chain(o.steps.iter().filter_map(|s| s.when.as_ref()));
        for w in whens {
            check_facts(&w.facts, vocab)
                .map_err(|e| format!("{}: invalid offer: when: {e}", o.id))?;
        }
    }
    Ok(())
}

/// A capability's checks beyond its schema: its `when.facts` name facts of `vocab` and their
/// values (None: checked later).
pub fn validate_capability(cap: &Capability, vocab: Option<&FactValues>) -> Result<(), String> {
    if let (Some(w), Some(vocab)) = (&cap.when, vocab) {
        check_facts(&w.facts, vocab).map_err(|e| format!("invalid capability: /when: {e}"))?;
    }
    Ok(())
}

/// A check target's fields that depend on each other.
fn check_target_fields(c: &CheckTarget) -> Result<(), String> {
    if c.format_stdin.is_some() && !matches!(c.stage, Stage::Format | Stage::Lint) {
        return Err("invalid rule: format_stdin is for stages format and lint".into());
    }
    if c.fix_lints.is_some() && (c.fix_run.is_none() || c.changed_run.is_none()) {
        return Err("invalid rule: fix_lints needs fix_run and changed_run".into());
    }
    if c.branch_base() && (c.fix_run.is_some() || c.fix_lints.is_some() || c.format_stdin.is_some())
    {
        return Err(
            "invalid rule: base: branch is for a check of the branch as a whole; fix_run, fix_lints and format_stdin judge the change itself"
                .into(),
        );
    }
    if c.config_files.is_some() && c.stage != Stage::Lint {
        return Err("invalid rule: config_files is for stage lint".into());
    }
    Ok(())
}

fn where_ok(w: &WhereCondition) -> bool {
    match w {
        WhereCondition::Deprecated(b) => *b,
        WhereCondition::Not(inner) => where_ok(inner),
        _ => true,
    }
}

/// The checks of a rule's fields that depend on each other.
fn check_fields(rule: &Rule) -> Result<(), String> {
    if rule.review.is_some()
        && !rule.enforce.iter().any(|t| match t {
            Target::Guard(g) => g.decision == Decision::Ask,
            Target::Permission(p) => p.decision == Decision::Ask && p.via == PermissionVia::Hook,
            Target::Check(c) => c.run.trim() == "forge_test_edits",
            _ => false,
        })
    {
        return Err("invalid rule: review is the question for an ask: it needs a guard ask target, a permission ask target decided by the hook, or the test-edit check".into());
    }
    check_behaviour(rule)?;
    for t in &rule.enforce {
        if let Target::Permission(p) = t {
            if p.via == PermissionVia::Hook
                && !crate::permission::is_file_rule(&p.rule)
                && !(rule.history.is_some() && crate::permission::is_search_rule(&p.rule))
            {
                return Err(format!(
                    "invalid rule: permission {} with via: hook decides a file tool (Read, Edit, Write, MultiEdit, NotebookEdit; Grep and Glob with history); a Bash command is a guard target",
                    p.rule
                ));
            }
            if p.reason.is_some() && p.via != PermissionVia::Hook {
                return Err("invalid rule: a permission target's reason is read only when the hook decides it (via: hook)".into());
            }
        }
    }
    if rule
        .when
        .as_ref()
        .is_some_and(|w| w.note.is_some() && w.facts.is_empty())
    {
        return Err("invalid rule: when: a note is read only when facts leave the rule out".into());
    }
    for deps in [
        rule.when.as_ref().map(|w| &w.deps),
        rule.examples.as_ref().and_then(|e| e.deps.as_ref()),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(d) = deps.iter().find(|d| d.version.is_none()) {
            return Err(format!(
                "invalid rule: dependency {} needs a version",
                d.name
            ));
        }
    }
    for t in &rule.enforce {
        match t {
            Target::Guard(g)
                if g.command.is_none() && g.check.is_none() && rule.history.is_none() =>
            {
                return Err("invalid rule: a guard target needs command or check".into());
            }
            Target::Guard(g)
                if g.command.is_none() && g.check == Some(GuardCheck::PreTurnChanges) =>
            {
                return Err(
                    "invalid rule: the pre-turn-changes check judges what command matched: it needs a command".into(),
                );
            }
            Target::Guard(g)
                if (g.check == Some(GuardCheck::PackageManager)) != g.fact.is_some() =>
            {
                return Err(
                    "invalid rule: the package-manager check names its fact (`fact: python.pm`), and only it does".into(),
                );
            }
            Target::Guard(g) if g.check.is_some_and(|c| c.decision() != g.decision) => {
                let c = g.check.expect("checked above");
                return Err(format!(
                    "invalid rule: the {c} check's decision is {}, not {}",
                    c.decision(),
                    g.decision
                ));
            }
            Target::AstGrep(a) if a.where_.is_some() || a.needs.is_some() => {
                if a.where_.is_none() {
                    return Err("invalid rule: needs requires where".into());
                }
                if !matches!(a.mode, Mode::Forbid | Mode::Advise) {
                    return Err("invalid rule: a where target's mode is forbid or advise".into());
                }
                if !a.where_.iter().flatten().all(|(_, w)| where_ok(w)) {
                    return Err(
                        "invalid rule: where deprecated is written `deprecated: true`".into(),
                    );
                }
            }
            Target::Check(c) => check_target_fields(c)?,
            Target::Keys(k) => {
                crate::keys::validate(k).map_err(|e| format!("invalid rule: {e}"))?;
                if let Some(tool) = &k.config
                    && crate::adapter::Adapter::builtin(tool)
                        .and_then(|a| a.config.clone())
                        .is_none()
                {
                    return Err(format!(
                        "invalid rule: keys config {tool}: no adapter says where {tool} is configured"
                    ));
                }
            }
            t if crate::files::is_file_target(t) => {
                crate::files::validate(t).map_err(|e| format!("invalid rule: {e}"))?;
            }
            _ => {}
        }
    }
    crate::files::validate_rule(rule).map_err(|e| format!("invalid rule: {e}"))?;
    let advise: Vec<bool> = rule
        .enforce
        .iter()
        .filter_map(|t| match t {
            Target::Keys(k) => Some(k.advise),
            _ => None,
        })
        .collect();
    if advise.iter().any(|a| *a) && advise.iter().any(|a| !*a) {
        return Err(
            "invalid rule: a rule's keys targets run as one check: all advise, or none".into(),
        );
    }
    Ok(())
}

/// The behaviour fields (§6.2): `once` on a deny the hook decides; `history` with only such
/// targets, its kinds named once, each call by a tool or a command.
fn check_behaviour(rule: &Rule) -> Result<(), String> {
    for t in &rule.enforce {
        let (once, decision, hook) = match t {
            Target::Guard(g) => (g.once, g.decision, true),
            Target::Permission(p) => (p.once, p.decision, p.via == PermissionVia::Hook),
            _ => (None, Decision::Deny, false),
        };
        if let Some(o) = once {
            if o == crate::model::Once::Session(false) {
                return Err("invalid rule: once is true or {quiet: <seconds>}".into());
            }
            if decision != Decision::Deny || !hook {
                return Err(
                    "invalid rule: once is for a deny the hook decides (a guard target, or a permission target with via: hook)".into(),
                );
            }
        }
    }
    if rule.is_behaviour()
        && rule
            .enforce
            .iter()
            .any(|t| matches!(t, Target::Guard(g) if g.check.is_some()))
    {
        return Err(
            "invalid rule: a guard check is judged by the guard; a rule with history or once has guard targets with a command or none".into(),
        );
    }
    let Some(h) = &rule.history else {
        return Ok(());
    };
    if let Some(t) = rule.enforce.iter().find(|t| match t {
        Target::Guard(_) => false,
        Target::Permission(p) => p.via != PermissionVia::Hook,
        _ => true,
    }) {
        return Err(format!(
            "invalid rule: a rule with history decides calls in the hook: its targets are guard targets and permission targets with via: hook, not {}",
            t.kind()
        ));
    }
    let mut kinds: Vec<&str> = Vec::new();
    for k in &h.count {
        if kinds.contains(&k.kind.as_str()) {
            return Err(format!(
                "invalid rule: history kind {} is counted twice",
                k.kind
            ));
        }
        kinds.push(&k.kind);
    }
    if h.total.is_none() && h.count.iter().all(|k| k.limit.is_none()) {
        return Err(
            "invalid rule: history needs a limit or a total: the condition never holds".into(),
        );
    }
    for c in h.count.iter().flat_map(|k| &k.calls).chain(&h.reset) {
        if c.tool.is_some() == c.command.is_some() {
            return Err("invalid rule: a history call is a tool or a command, one of them".into());
        }
        if c.tool.as_deref() == Some("Bash") {
            return Err("invalid rule: a Bash call in history is a command".into());
        }
    }
    Ok(())
}

/// Checks a rule's targets and roles (beyond the schema).
pub fn validate_rule(rule: &Rule, known_roles: &RoleDefs) -> Result<(), String> {
    if !crate::language::is_known(rule.scope.language.as_str()) {
        let mut names: Vec<&str> = crate::language::builtin().iter().map(|l| l.name).collect();
        names.push(crate::language::ANY);
        return Err(format!(
            "invalid rule: scope.language {} is not a language the packs declare ({})",
            rule.scope.language,
            names.join(", ")
        ));
    }
    check_fields(rule)?;
    // the checker runs a rule's first ast-grep target and first grep target only (§6)
    for (kind, n) in [
        (
            "ast-grep",
            rule.enforce
                .iter()
                .filter(|t| matches!(t, Target::AstGrep(_)))
                .count(),
        ),
        (
            "grep",
            rule.enforce
                .iter()
                .filter(|t| matches!(t, Target::Grep(_)))
                .count(),
        ),
    ] {
        if n > 1 {
            return Err(format!(
                "invalid rule: {n} {kind} targets; a rule has at most one (split it into several rules, one per pattern or mode)"
            ));
        }
    }
    for t in &rule.enforce {
        match t {
            Target::Check(c) => {
                for command in c.commands() {
                    // single-quoted text is data, not a command of this shell
                    let code = SINGLE_QUOTED.replace_all(command, "''");
                    let code = FORGE_DO.replace_all(&code, "forge_do _");
                    for (tool, re) in DIRECT.iter() {
                        if re.is_match(&code) {
                            return Err(format!(
                                "invalid rule: run {tool} as \"forge_do {tool} <operation>\" (§16: its adapter knows how each release does it)"
                            ));
                        }
                    }
                    if let Some(tool) = direct_dashed_tools(command).first() {
                        return Err(format!(
                            "invalid rule: run {tool} as \"forge_exec_tool {tool}\" (a name with \"-\" has no wrapper function, so it would not be the project's own)"
                        ));
                    }
                }
            }
            Target::Grep(g) if g.installs.is_some() => {
                if !g.pattern.is_empty() || g.patterns.is_some() || g.records.is_none() {
                    return Err(
                        "invalid rule: a grep target's installs read records, instead of a pattern"
                            .into(),
                    );
                }
                let i = g.installs.as_ref().expect("installs");
                let kinds: &[&str] = match i.which {
                    crate::model::InstallsWhich::Any => &["sync", "requirements"],
                    crate::model::InstallsWhich::Unlocked => &["option", "instead", "packages"],
                };
                for k in kinds {
                    if !i.says.contains_key(*k) {
                        return Err(format!("invalid rule: installs says nothing for {k}"));
                    }
                }
                if let Some(k) = i.says.keys().find(|k| !kinds.contains(&k.as_str())) {
                    return Err(format!(
                        "invalid rule: installs {}: says {k}? (it says {})",
                        if matches!(i.which, crate::model::InstallsWhich::Any) {
                            "any"
                        } else {
                            "unlocked"
                        },
                        kinds.join(", ")
                    ));
                }
            }
            Target::Grep(g) => match (g.pattern.is_empty(), &g.patterns) {
                (true, None) => {
                    return Err("invalid rule: a grep target has a pattern, or patterns".into());
                }
                (false, Some(_)) => {
                    return Err(
                        "invalid rule: a grep target has a pattern or patterns, not both".into(),
                    );
                }
                (false, None) if g.table.is_some() => {
                    return Err(
                        "invalid rule: a grep target's table renders its patterns (§6.2)".into(),
                    );
                }
                _ if g.records.is_none()
                    && (!g.key.is_empty() || g.after.is_some() || g.installs.is_some()) =>
                {
                    return Err(
                        "invalid rule: key, after and installs read records: give records".into(),
                    );
                }
                _ => {}
            },
            Target::AstGrep(a) => {
                // deprecated uses are answered where the language's types engine says so (§15.7)
                let where_json = serde_json::to_string(&a.where_.clone().unwrap_or_default())
                    .unwrap_or_default();
                if let Some(t) =
                    crate::language::get(rule.scope.language.as_str()).and_then(|l| l.types)
                    && !t.deprecated
                    && where_json.contains("\"deprecated\"")
                {
                    return Err(format!(
                        "invalid rule: where deprecated is not answered for {} by its types engine ({}) (§15.7)",
                        rule.scope.language, t.says
                    ));
                }
            }
            _ => {}
        }
    }
    let unknown = roles::unknown_roles(rule, known_roles);
    if !unknown.is_empty() {
        let names: Vec<String> = unknown.iter().map(|r| format!("@{r}")).collect();
        return Err(format!(
            "invalid rule: unknown file role {} (§15.4)",
            names.join(", ")
        ));
    }
    Ok(())
}

/// Checks a role's config (beyond the schema): each source names one file and one way to
/// read it, regular expressions compile, `when` and `unless` name the part's values.
pub fn validate_role(role: &Role) -> Result<(), String> {
    let invalid = |m: String| Err(format!("invalid role: {m}"));
    let regex = |what: &str, re: &str| -> Result<(), String> {
        regex::Regex::new(re)
            .map(|_| ())
            .map_err(|e| format!("invalid role: {what} {re:?} is not a regular expression: {e}"))
    };
    let source = |s: &RoleSource| -> Result<(), String> {
        let reads = [
            s.ini.is_some(),
            s.toml.is_some(),
            s.json.is_some(),
            s.yaml.is_some(),
            s.text,
            s.regex.is_some(),
        ]
        .iter()
        .filter(|x| **x)
        .count();
        match (&s.file, &s.exists) {
            (Some(_), None) if reads == 1 => {}
            (Some(f), None) => {
                return invalid(format!(
                    "source {f}: give one of ini, toml, json, yaml, text, regex"
                ));
            }
            (None, Some(_)) if reads == 0 => {}
            _ => return invalid("a source is {file, <how>} or {exists}".into()),
        }
        if s.even_empty && s.ini.is_none() {
            return invalid("even_empty is for an ini source".into());
        }
        if s.is.is_some() && s.toml.is_none() && s.json.is_none() && s.yaml.is_none() {
            return invalid("is is for a toml, json or yaml source".into());
        }
        if let Some(re) = &s.regex {
            regex("source regex", re)?;
        }
        Ok(())
    };
    let value = |name: &str, v: &RoleValue| -> Result<(), String> {
        if let Some(s) = &v.from {
            source(s)?;
        }
        for re in v.regex.iter().flat_map(|r| r.as_slice()) {
            regex(&format!("value {name}: regex"), re)?;
        }
        for re in v.matches.iter().chain(&v.dirname_if).chain(&v.extract) {
            regex(&format!("value {name}:"), re)?;
        }
        if let Some(sp) = &v.split
            && sp.sep.is_some() == sp.by.is_some()
        {
            return invalid(format!("value {name}: split has sep or by"));
        }
        Ok(())
    };
    let names = |values: &indexmap::IndexMap<String, RoleValue>, lists: &[&Vec<String>]| {
        for n in lists.iter().copied().flatten() {
            if !values.contains_key(n) {
                return invalid(format!("{n} is not a value of its part"));
            }
        }
        Ok(())
    };
    for part in &role.config {
        if part.nearest.is_some() && !part.from.is_empty() {
            return invalid("a part reads from or nearest, not both".into());
        }
        for s in &part.from {
            source(s)?;
        }
        for (n, v) in &part.values {
            value(n, v)?;
        }
        names(&part.values, &[&part.when, &part.unless])?;
        if part.patterns.is_empty() && part.each.is_none() {
            return invalid("a part gives patterns or reads each file".into());
        }
        if let Some(each) = &part.each {
            if let Some(re) = &each.matches {
                regex("each matches", re)?;
            }
            for (n, v) in &each.values {
                value(n, v)?;
            }
            names(&each.values, &[&each.when])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{adapter_facts, builtin_facts, direct_dashed_tools};

    /// The facts the built-in adapters' commands name are declared, with their values.
    #[test]
    fn adapters_name_declared_facts() {
        for a in crate::adapter::Adapters::builtin().all().unwrap() {
            adapter_facts(&a, builtin_facts()).unwrap_or_else(|e| panic!("{}: {e}", a.tool));
        }
    }

    #[test]
    fn dashed_tools() {
        assert_eq!(direct_dashed_tools("vue-tsc --noEmit"), ["vue-tsc"]);
        assert!(direct_dashed_tools("forge_exec_tool vue-tsc --noEmit").is_empty());
        assert!(direct_dashed_tools("echo x-vue-tsc").is_empty());
    }
}

//! `ast-grep` enforcements (04.21–04.29), with ast-grep linked as a library: the rule object compiled in memory for
//! its language's grammar, each judged file parsed, suppression comments applied as ast-grep applies them.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ast_grep_config::{CombinedScan, GlobalRules, RuleConfig, SerializableRuleConfig};
use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::SupportLang;
use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind, record};
use forge_packs::model::ast::AstRule;
use forge_packs::model::items::{AstGrep, TypeSpec, TypeTest};
use forge_sdk::types::{Binding, Match, OneOrMany, Question, Spec, Verdict};
use serde_json::Value;

use super::{Done, Exec, Job};
use crate::outcome::{Ran, RuleRun, Skip, not_checked};

/// The grammars this build links (the `tree-sitter-*` features of this crate).
const LINKED: [SupportLang; 11] = [
    SupportLang::C,
    SupportLang::Go,
    SupportLang::Hcl,
    SupportLang::Java,
    SupportLang::Php,
    SupportLang::Python,
    SupportLang::Ruby,
    SupportLang::Rust,
    SupportLang::Tsx,
    SupportLang::TypeScript,
    SupportLang::Yaml,
];

/// An ast-grep rule compiled for its grammar.
pub(crate) struct Compiled {
    pub(crate) lang: SupportLang,
    pub(crate) config: RuleConfig<SupportLang>,
}

impl Compiled {
    /// `rule` as an ast-grep rule configuration named `id` (what an `ast-grep-ignore` comment names, 04.26).
    fn new(id: &str, rule: &AstRule) -> Result<Compiled, String> {
        let name = rule.grammar();
        let lang = name.parse::<SupportLang>().ok().filter(|l| LINKED.contains(l));
        let lang = lang.ok_or_else(|| format!("this Forge has no grammar {name}"))?;
        if lang == SupportLang::Php
            && let Some(name) = rule.object().values().find_map(php_variable)
        {
            return Err(format!(
                "`{name}` in a pattern of PHP does not stand for the variable: write `$A`, and `constraints: {{A: {{regex: '^\\{name}$'}}}}`"
            ));
        }
        let mut doc = rule.object().clone();
        doc.insert("id".into(), Value::String(id.to_owned()));
        doc.insert("language".into(), Value::String(lang.to_string()));
        let ser: SerializableRuleConfig<SupportLang> =
            serde_json::from_value(Value::Object(doc)).map_err(|e| e.to_string())?;
        let config = RuleConfig::try_from(ser, &GlobalRules::default()).map_err(|e| whole(&e))?;
        Ok(Compiled { lang, config })
    }
}

/// The variables that PHP itself names, written as ast-grep writes a wildcard.
const SUPERGLOBALS: [&str; 9] =
    ["GLOBALS", "_COOKIE", "_ENV", "_FILES", "_GET", "_POST", "_REQUEST", "_SERVER", "_SESSION"];

/// The first variable that a `pattern` in `rule` means and does not name: ast-grep reads one of [`SUPERGLOBALS`] as a
/// wildcard, and `$_x` or `$Name`, which start as one, as a word that no code holds. `$$$_GET` is a wildcard of any
/// number of nodes.
fn php_variable(rule: &Value) -> Option<String> {
    let named = |pattern: &str| {
        let words = pattern.split('$').skip(1).zip(pattern.split('$')).enumerate();
        let one = words.filter(|(i, (_, before))| *i == 0 || !before.is_empty()).map(|(_, (word, _))| word);
        let mut names = one.filter_map(|word| word.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next());
        let starts_as_one = |name: &str| name.starts_with(|c: char| c == '_' || c.is_ascii_uppercase());
        let no_code = |name: &str| starts_as_one(name) && name.contains(|c: char| c.is_ascii_lowercase());
        names.find(|name| SUPERGLOBALS.contains(name) || no_code(name)).map(|name| format!("${name}"))
    };
    match rule {
        Value::Object(map) => map.iter().find_map(|(key, value)| match value {
            Value::String(pattern) if matches!(key.as_str(), "pattern" | "context") => named(pattern),
            value => php_variable(value),
        }),
        Value::Array(rules) => rules.iter().find_map(php_variable),
        _ => None,
    }
}

/// `source`, a page, with the text outside its `<?php … ?>` blanked and every byte of code at its place: ast-grep
/// parses it with the grammar of code alone, which reads that text as code. `None` when it does not parse.
fn code_of_page(source: &str) -> Option<String> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_php::LANGUAGE_PHP.into()).ok()?;
    let page = parser.parse(source, None)?;
    let mut code = source.as_bytes().to_vec();
    let mut left = vec![page.root_node()];
    while let Some(node) = left.pop() {
        if !matches!(node.kind(), "text" | "php_tag" | "php_end_tag") {
            left.extend(node.children(&mut node.walk()));
            continue;
        }
        let outside = code.get_mut(node.byte_range())?;
        outside.iter_mut().filter(|byte| **byte != b'\n').for_each(|byte| *byte = b' ');
        // `?>` ends the statement before it
        if let (Some(first), "php_end_tag") = (outside.first_mut(), node.kind()) {
            *first = b';';
        }
    }
    String::from_utf8(code).ok()
}

/// What `error` says, and what each error it comes from does.
fn whole(error: &dyn std::error::Error) -> String {
    let causes = std::iter::successors(error.source(), |e| e.source()).map(|e| format!(": {e}"));
    std::iter::once(error.to_string()).chain(causes).collect()
}

/// The rules compiled so far in this process, by id, grammar and object.
static COMPILED: LazyLock<Mutex<BTreeMap<String, Arc<Compiled>>>> = LazyLock::new(Mutex::default);

/// `rule` compiled under the name `id`, once in the process. The load compiled it to accept it (04.22), so an error
/// is a broken Forge.
pub(crate) fn compiled(id: &str, rule: &AstRule) -> Result<Arc<Compiled>, String> {
    let object = serde_json::to_string(rule.object()).map_err(|e| e.to_string())?;
    let key = format!("{id}\0{}\0{object}", rule.grammar());
    let held = |of: &BTreeMap<String, Arc<Compiled>>| of.get(&key).cloned();
    if let Some(c) = held(&COMPILED.lock().unwrap_or_else(PoisonError::into_inner)) {
        return Ok(c);
    }
    let new =
        Arc::new(Compiled::new(id, rule).map_err(|why| format!("the ast-grep rule {id} does not compile: {why}"))?);
    Ok(COMPILED.lock().unwrap_or_else(PoisonError::into_inner).entry(key).or_insert(new).clone())
}

/// The grammars this build parses sources with, as a language names them.
pub(crate) fn grammars() -> Vec<String> {
    LINKED.iter().map(|l| l.to_string().to_lowercase()).collect()
}

/// Whether `rule` compiles for its grammar (04.22).
pub(crate) fn check(rule: &AstRule) -> Result<(), String> {
    Compiled::new("check", rule).map(|_| ())
}

/// One match: its 1-based first line, the text of that line within the match, and the code each of `vars` is
/// bound to.
pub(crate) struct Hit {
    pub(crate) line: u32,
    pub(crate) first: String,
    pub(crate) bindings: BTreeMap<String, Binding>,
    /// What replaces it, when the rule says so.
    edit: Option<Edit>,
}

/// A part of a text, and what is written there instead.
pub(crate) struct Edit {
    at: Range<usize>,
    text: String,
}

/// Each match of `rule` in `source`, in line order, with what the metavariables `vars` (names without `$`) bound.
pub(crate) fn hits(rule: &Compiled, source: &str, vars: &[&str]) -> Vec<Hit> {
    let page = (rule.lang == SupportLang::Php).then(|| code_of_page(source)).flatten();
    let code = page.as_deref().unwrap_or(source);
    let root = rule.lang.ast_grep(code);
    let scan = CombinedScan::new(vec![&rule.config]);
    let result = scan.scan(&root, false);
    let mut hits: Vec<Hit> = result
        .matches
        .into_iter()
        .flat_map(|(_, ms)| ms)
        .map(|m| {
            let env = m.get_env();
            let bindings = vars
                .iter()
                .filter_map(|v| {
                    let node = env.get_match(v)?;
                    let range = node.range();
                    Some((
                        (*v).to_owned(),
                        Binding { start: range.start, end: range.end, text: node.text().into_owned() },
                    ))
                })
                .collect();
            let first = m.text().lines().next().unwrap_or_default().trim().to_owned();
            let edit = rule.config.fixer.first().map(|fix| {
                let edit = m.make_edit(&rule.config.matcher, fix);
                let at = edit.position..edit.position + edit.deleted_length;
                Edit { at, text: String::from_utf8_lossy(&edit.inserted_text).into_owned() }
            });
            // what holds text outside the code is not written again: the match does not have that text
            let edit = edit.filter(|edit| source.get(edit.at.clone()) == code.get(edit.at.clone()));
            Hit { line: u32::try_from(m.start_pos().line() + 1).unwrap_or(u32::MAX), first, bindings, edit }
        })
        .collect();
    hits.sort_by_key(|h| h.line);
    hits
}

/// A `where` test as the question the type service is asked (04.27, 06 Formats).
fn question(test: &TypeTest) -> Question {
    let part = |v: &[String]| (!v.is_empty()).then(|| OneOrMany::Many(v.to_vec()));
    let specs = |s: &[TypeSpec]| {
        let list = s.iter().map(|t| Spec { package: part(&t.package), module: part(&t.module), name: part(&t.name) });
        OneOrMany::Many(list.collect())
    };
    match test {
        TypeTest::Type(s) => Question::Type(specs(s)),
        TypeTest::Declared(s) => Question::Declared(specs(s)),
        TypeTest::Deprecated => Question::Deprecated(true),
    }
}

/// Runs an `ast-grep` enforcement on the job's files.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, types: Option<&ToolId>) -> Done {
    let message = a.says.as_deref().unwrap_or(&job.rule.description);
    let read = rule(job, a).and_then(|rule| match a.mode {
        Some(mode) => Ok(super::pattern::counted(exec, job, mode, message, |text| hits(&rule, text, &[]).len())),
        None => matches(exec, job, a, &rule, types).map(|(matches, notes)| {
            let hits = matches.into_iter().map(|(file, hit)| (file, hit.line, message.to_owned()));
            let mut done = super::pattern::found(exec, job, hits);
            done.notes.extend(notes);
            done
        }),
    });
    read.unwrap_or_else(|why| *why)
}

/// Writes each match of an enforcement in the job's files as its `fix` says; what it could not judge, its own run says.
pub(crate) fn rewrite(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, types: Option<&ToolId>) -> Done {
    let read = rule(job, a).and_then(|rule| matches(exec, job, a, &rule, types));
    let mut edits: BTreeMap<String, Vec<Edit>> = BTreeMap::new();
    for (file, hit) in read.map(|(matches, _)| matches).unwrap_or_default() {
        edits.entry(file).or_default().extend(hit.edit);
    }
    let before = super::action::snapshot(exec.root, &edits.keys().cloned().collect::<Vec<_>>());
    for (file, edits) in edits {
        let at = exec.root.join(&file);
        // a text of other bytes than UTF-8 is not written again
        let written = std::fs::read_to_string(&at).ok().map(|text| edited(text, edits));
        if let Some(Err(e)) = written.map(|text| std::fs::write(&at, text)) {
            let why = format!("{file} could not be written: {e}");
            return Done::of(RuleRun::Ran(Ran::Failed(super::action::failure(job, why))));
        }
    }
    super::action::applied(exec, job, before, "its fix")
}

/// `text` with each of `edits` made; of two that overlap, the first.
fn edited(mut text: String, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|edit| edit.at.start);
    let mut end = 0;
    edits.retain(|edit| {
        let apart = edit.at.start >= end;
        end = if apart { edit.at.end } else { end };
        apart
    });
    for edit in edits.into_iter().rev() {
        text.replace_range(edit.at, &edit.text);
    }
    text
}

/// The rule of `a`, compiled.
fn rule(job: &Job<'_>, a: &AstGrep) -> Result<Arc<Compiled>, Box<Done>> {
    let failed = |why| Box::new(Done::of(RuleRun::Ran(Ran::Failed(super::action::failure(job, why)))));
    compiled(job.rule.id.as_str(), &a.rule).map_err(failed)
}

/// Matches, each with the file it is in.
type Located = Vec<(String, Hit)>;

/// Each match in the job's files, with its file; with `where` (04.27, 04.28) those the unit's type service confirms,
/// and a note for what it could not check. `Err`: how the job ends when the service cannot answer.
fn matches(
    exec: &Exec<'_>,
    job: &Job<'_>,
    a: &AstGrep,
    rule: &Compiled,
    types: Option<&ToolId>,
) -> Result<(Located, Vec<Note>), Box<Done>> {
    let questions: BTreeMap<String, Question> = a.where_.iter().map(|(v, t)| (v.clone(), question(t))).collect();
    let vars: Vec<&str> = questions.keys().map(String::as_str).collect();
    let texts = job.files.iter().filter_map(|f| Some((f, super::pattern::text(&exec.root.join(f))?)));
    let found: Vec<(String, Hit)> =
        texts.flat_map(|(f, text)| hits(rule, &text, &vars).into_iter().map(|hit| (f.clone(), hit))).collect();
    if questions.is_empty() || found.is_empty() {
        return Ok((found, Vec::new()));
    }
    let skipped = |why: &str| Box::new(Done::skipped(Skip::NeedsTypeService(why.to_owned())));
    let types = types.ok_or_else(|| skipped("no tool serves its language's types"))?;
    let left = exec.remaining().ok_or_else(|| Box::new(Done::skipped(Skip::BudgetSpent(exec.policy.budget))))?;
    let servers = exec.servers.ok_or_else(|| skipped("no repository runs a type service here"))?;
    let asked = |(file, hit): &(String, Hit)| Match {
        file: file.clone(),
        rule: job.rule.id.as_str().to_owned(),
        line: hit.line,
        bindings: hit.bindings.clone(),
        questions: questions.clone(),
    };
    let asked: Vec<Match> = found.iter().map(asked).collect();
    let verdicts = servers.verdicts(&job.unit.dir, types, &asked, left).map_err(|e| skipped(&e.to_string()))?;
    let (mut held, mut notes) = (Vec::new(), Vec::new());
    for (hit, verdict) in found.into_iter().zip(verdicts) {
        match verdict {
            Verdict::Holds => held.push(hit),
            Verdict::Fails => {}
            // one note per reason (06.164: a package the server cannot import, said once for all its matches)
            Verdict::Unchecked { why } => {
                record(&mut notes, not_checked(NoteKind::NotEnforced, &why).about(&job.rule.id));
            }
        }
    }
    Ok((held, notes))
}

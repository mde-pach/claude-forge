//! `ast-grep` enforcements (04.21–04.29), with ast-grep linked as a library: the rule object compiled in memory for
//! its language's grammar, each judged file parsed, suppression comments applied as ast-grep applies them.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ast_grep_config::{CombinedScan, GlobalRules, RuleConfig, SerializableRuleConfig};
use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::SupportLang;
use forge_core::output::{NoteKind, record};
use forge_packs::model::ast::AstRule;
use forge_packs::model::items::{AstGrep, TypeSpec, TypeTest};
use forge_sdk::Grammars;
use forge_sdk::types::{Binding, Match, OneOrMany, Question, Spec, Verdict};
use serde_json::Value;

use super::{Done, Exec, Job};
use crate::outcome::{Ran, RuleRun, Skip, not_checked};

/// The grammars this build links (the `tree-sitter-*` features of this crate).
const LINKED: [SupportLang; 4] = [SupportLang::Python, SupportLang::Tsx, SupportLang::TypeScript, SupportLang::Yaml];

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
        let mut doc = rule.object().clone();
        doc.insert("id".into(), Value::String(id.to_owned()));
        doc.insert("language".into(), Value::String(lang.to_string()));
        let ser: SerializableRuleConfig<SupportLang> =
            serde_json::from_value(Value::Object(doc)).map_err(|e| e.to_string())?;
        let config = RuleConfig::try_from(ser, &GlobalRules::default()).map_err(|e| e.to_string())?;
        Ok(Compiled { lang, config })
    }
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

/// The grammars this build parses sources with and the check of an ast-grep rule against one: what the composition
/// root gives the loader (04.22).
#[derive(Debug, Clone, Copy, Default)]
pub struct AstGrammars;

impl Grammars for AstGrammars {
    fn grammars(&self) -> Vec<String> {
        LINKED.iter().map(|l| l.to_string().to_lowercase()).collect()
    }

    fn check_ast_grep(&self, rule: &AstRule) -> Result<(), String> {
        Compiled::new("check", rule).map(|_| ())
    }
}

/// One match: its 1-based first line, the text of that line within the match, and the code each of `vars` is
/// bound to.
pub(crate) struct Hit {
    pub(crate) line: u32,
    pub(crate) first: String,
    pub(crate) bindings: BTreeMap<String, Binding>,
}

/// Each match of `rule` in `source`, in line order, with what the metavariables `vars` (names without `$`) bound.
pub(crate) fn hits(rule: &Compiled, source: &str, vars: &[&str]) -> Vec<Hit> {
    let root = rule.lang.ast_grep(source);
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
            Hit { line: u32::try_from(m.start_pos().line() + 1).unwrap_or(u32::MAX), first, bindings }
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
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, types: Option<&str>) -> Done {
    let rule = match compiled(job.rule.id.as_str(), &a.rule) {
        Ok(c) => c,
        Err(why) => return Done::of(RuleRun::Ran(Ran::Failed(super::action::failure(job, why)))),
    };
    if !a.where_.is_empty() {
        return typed(exec, job, a, &rule, types);
    }
    let message = job.rule.description.as_str();
    super::pattern::run(exec, job, a.mode, |text| {
        hits(&rule, text, &[]).into_iter().map(|h| (h.line, message.to_owned())).collect()
    })
}

/// A `forbid` enforcement with `where` (04.27, 04.28): its matches, each kept only when the unit's type service
/// confirms it; skipped with the reason when the service cannot answer.
fn typed(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, rule: &Compiled, types: Option<&str>) -> Done {
    let questions: BTreeMap<String, Question> = a.where_.iter().map(|(v, t)| (v.clone(), question(t))).collect();
    let vars: Vec<&str> = questions.keys().map(String::as_str).collect();
    let mut asked = Vec::new();
    for f in &job.files {
        let held = forge_core::fs::Content::read(&exec.root.join(f)).held();
        let Some(held) = held.filter(|h| !super::is_binary(h.bytes())) else {
            continue;
        };
        for hit in hits(rule, &String::from_utf8_lossy(held.bytes()), &vars) {
            asked.push(Match {
                file: f.clone(),
                rule: job.rule.id.as_str().to_owned(),
                line: hit.line,
                bindings: hit.bindings,
                questions: questions.clone(),
            });
        }
    }
    if asked.is_empty() {
        return Done::of(RuleRun::Ran(Ran::Clean));
    }
    let Some(types) = types else {
        return Done::skipped(Skip::NeedsTypeService("no tool serves its language's types".to_owned()));
    };
    let Some(left) = exec.remaining() else {
        return Done::skipped(Skip::BudgetSpent(exec.policy.budget));
    };
    let Some(servers) = exec.servers else {
        return Done::skipped(Skip::NeedsTypeService("no repository runs a type service here".to_owned()));
    };
    let verdicts = match servers.verdicts(&job.unit.dir, types, &asked, left) {
        Ok(v) => v,
        Err(e) => return Done::skipped(Skip::NeedsTypeService(e.to_string())),
    };
    let severity = super::rule_severity(job.rule);
    let mut findings = Vec::new();
    let mut notes = Vec::new();
    for (m, verdict) in asked.iter().zip(verdicts) {
        match verdict {
            Verdict::Holds => {
                findings.push(super::finding_at(
                    &job.rule.id,
                    severity,
                    &m.file,
                    Some(m.line),
                    job.rule.description.clone(),
                ));
            }
            Verdict::Fails => {}
            // one note per reason (06.164: a package the server cannot import, said once for all its matches)
            Verdict::Unchecked { why } => {
                record(&mut notes, not_checked(NoteKind::NotEnforced, &why).about(&job.rule.id));
            }
        }
    }
    let found = super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
    let mut done = Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }));
    done.notes.extend(notes);
    done
}

//! `ast-grep` enforcements (04.21–04.29), with ast-grep linked as a library: the rule object compiled in memory for
//! its language's grammar, each judged file parsed, suppression comments applied as ast-grep applies them.

use std::collections::BTreeMap;

use ast_grep_config::{CombinedScan, GlobalRules, RuleConfig, SerializableRuleConfig};
use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::SupportLang;
use forge_core::output::{Note, NoteKind, NoteSubject, Severity};
use forge_packs::model::items::{AstGrep, PatternMode, TypeTest};
use forge_sdk::Grammars;
use forge_sdk::types::{Binding, Match, Question, Verdict};
use serde_json::{Map, Value};

use super::{Done, Exec, Job};
use crate::outcome::{Ran, RuleRun, Skip};

/// The grammars this build links (the `tree-sitter-*` features of this crate).
const LINKED: [SupportLang; 4] = [SupportLang::Python, SupportLang::Tsx, SupportLang::TypeScript, SupportLang::Yaml];

/// The grammar named `name`, when this build links it.
pub(crate) fn grammar(name: &str) -> Option<SupportLang> {
    name.parse::<SupportLang>().ok().filter(|l| LINKED.contains(l))
}

/// The rule object as an ast-grep rule configuration.
pub(crate) fn compile(
    id: &str,
    lang: SupportLang,
    rule: &Map<String, Value>,
) -> Result<RuleConfig<SupportLang>, String> {
    let mut doc = rule.clone();
    doc.insert("id".into(), Value::String(id.to_owned()));
    doc.insert("language".into(), Value::String(lang.to_string()));
    let ser: SerializableRuleConfig<SupportLang> =
        serde_json::from_value(Value::Object(doc)).map_err(|e| e.to_string())?;
    RuleConfig::try_from(ser, &GlobalRules::default()).map_err(|e| e.to_string())
}

/// The grammars this build parses sources with and the check of an ast-grep rule against one: what the composition
/// root gives the loader (04.22).
#[derive(Debug, Clone, Copy, Default)]
pub struct AstGrammars;

impl Grammars for AstGrammars {
    fn grammars(&self) -> Vec<String> {
        LINKED.iter().map(|l| l.to_string().to_lowercase()).collect()
    }

    fn check_ast_grep(&self, name: &str, rule: &Value) -> Result<(), String> {
        let lang = grammar(name).ok_or_else(|| format!("this Forge has no grammar {name}"))?;
        let Value::Object(map) = rule else {
            return Err("the rule is not an object".to_owned());
        };
        compile("check", lang, map).map(|_| ())
    }
}

/// One match: its 1-based first line and the code each of `vars` is bound to.
struct Hit {
    line: u32,
    bindings: BTreeMap<String, Binding>,
}

/// Each match of `config` in `source`, in line order, with what the metavariables `vars` (names without `$`) bound.
fn hits(config: &RuleConfig<SupportLang>, lang: SupportLang, source: &str, vars: &[&str]) -> Vec<Hit> {
    let root = lang.ast_grep(source);
    let scan = CombinedScan::new(vec![config]);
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
            Hit { line: u32::try_from(m.start_pos().line() + 1).unwrap_or(u32::MAX), bindings }
        })
        .collect();
    hits.sort_by_key(|h| h.line);
    hits
}

/// The 1-based first line of each match of `config` in `source`.
fn matches(config: &RuleConfig<SupportLang>, lang: SupportLang, source: &str) -> Vec<u32> {
    hits(config, lang, source, &[]).into_iter().map(|h| h.line).collect()
}

/// A `where` test as the question the type service is asked (04.27, 06 Formats).
fn question(test: &TypeTest) -> Result<Question, String> {
    let specs = |s: &forge_packs::model::Section| serde_json::from_value(s.value().clone()).map_err(|e| e.to_string());
    Ok(match test {
        TypeTest::Type(s) => Question::Type(specs(s)?),
        TypeTest::Declared(s) => Question::Declared(specs(s)?),
        TypeTest::Deprecated => Question::Deprecated(true),
        TypeTest::Not(t) => Question::Not(Box::new(question(t)?)),
    })
}

/// Runs an `ast-grep` enforcement on the job's files.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, grammar_name: &str, types: Option<&str>) -> Done {
    if !a.where_.is_empty() {
        return typed(exec, job, a, grammar_name, types);
    }
    let Some(lang) = grammar(grammar_name) else {
        return Done::skipped(Skip::DoesNotCompile(format!("this Forge has no grammar {grammar_name}")));
    };
    let config = match compile(job.rule.id.as_str(), lang, &a.rule) {
        Ok(c) => c,
        Err(why) => {
            return Done::skipped(Skip::DoesNotCompile(format!("the ast-grep rule does not compile: {why}")));
        }
    };
    let severity = super::rule_severity(job.rule);
    let read = |path: &std::path::Path| std::fs::read(path).ok().filter(|b| !super::is_binary(b));
    let count = |text: &[u8]| matches(&config, lang, &String::from_utf8_lossy(text)).len();
    let message = job.rule.description.clone();
    let listed = exec.policy.ratchet_matches == crate::policy::RatchetMatches::ListedAsAdvice;
    match (a.mode, exec.coverage.change(), listed) {
        (PatternMode::Forbid, _, _) | (PatternMode::NoIncrease, None, true) => {
            let severity = if a.mode == PatternMode::Forbid { severity } else { Severity::Advice };
            let mut findings = Vec::new();
            for f in &job.files {
                let Some(bytes) = read(&exec.root.join(f)) else {
                    continue;
                };
                for line in matches(&config, lang, &String::from_utf8_lossy(&bytes)) {
                    findings.push(super::finding_at(&job.rule.id, severity, f, Some(line), message.clone()));
                }
            }
            let found =
                super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
            Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
        }
        (PatternMode::NoIncrease | PatternMode::NoDecrease, None, _) => Done::of(RuleRun::NotApplicable),
        (mode, Some(change), _) => {
            let mut per_file = BTreeMap::new();
            for f in &job.files {
                let now = read(&exec.root.join(f)).map_or(0, |b| count(&b));
                let before = change.base_copy(f).and_then(|p| read(&p)).map_or(0, |b| count(&b));
                per_file.insert(f.clone(), (before, now));
            }
            super::pattern::ratchet(exec, job, mode, &per_file, severity)
        }
    }
}

/// A `forbid` enforcement with `where` (04.27, 04.28): its matches, each kept only when the unit's type service
/// confirms it; skipped with the reason when the service cannot answer.
fn typed(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, grammar_name: &str, types: Option<&str>) -> Done {
    let Some(lang) = grammar(grammar_name) else {
        return Done::skipped(Skip::DoesNotCompile(format!("this Forge has no grammar {grammar_name}")));
    };
    let config = match compile(job.rule.id.as_str(), lang, &a.rule) {
        Ok(c) => c,
        Err(why) => {
            return Done::skipped(Skip::DoesNotCompile(format!("the ast-grep rule does not compile: {why}")));
        }
    };
    let questions: BTreeMap<String, Question> =
        match a.where_.iter().map(|(v, t)| question(t).map(|q| (v.clone(), q))).collect() {
            Ok(q) => q,
            Err(why) => {
                return Done::skipped(Skip::DoesNotCompile(format!("its `where` cannot be asked: {why}")));
            }
        };
    let vars: Vec<&str> = questions.keys().map(String::as_str).collect();
    let mut asked = Vec::new();
    for f in &job.files {
        let Some(bytes) = std::fs::read(exec.root.join(f)).ok().filter(|b| !super::is_binary(b)) else {
            continue;
        };
        for hit in hits(&config, lang, &String::from_utf8_lossy(&bytes), &vars) {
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
    let verdicts = match exec.types.verdicts(&job.unit.dir, types, &asked, left) {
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
            Verdict::Unchecked { why } => notes.push(
                Note::new(NoteKind::NotEnforced, format!("not checked: {why}"))
                    .about(NoteSubject::Rule(job.rule.id.clone())),
            ),
        }
    }
    let found = super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
    let mut done = Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }));
    done.notes.extend(notes);
    done
}

//! `ast-grep` enforcements (04.21–04.29), with ast-grep linked as a library: the rule object compiled in memory for
//! its language's grammar, each judged file parsed, suppression comments applied as ast-grep applies them.

use std::collections::BTreeMap;

use ast_grep_config::{CombinedScan, GlobalRules, RuleConfig, SerializableRuleConfig};
use ast_grep_core::tree_sitter::LanguageExt;
use ast_grep_language::SupportLang;
use forge_core::output::Severity;
use forge_packs::model::items::{AstGrep, PatternMode};
use forge_sdk::Grammars;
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
pub(crate) fn compile(id: &str, lang: SupportLang, rule: &Map<String, Value>) -> Result<RuleConfig<SupportLang>, String> {
    let mut doc = rule.clone();
    doc.insert("id".into(), Value::String(id.to_owned()));
    doc.insert("language".into(), Value::String(lang.to_string()));
    let ser: SerializableRuleConfig<SupportLang> = serde_json::from_value(Value::Object(doc)).map_err(|e| e.to_string())?;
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
        let Value::Object(map) = rule else { return Err("the rule is not an object".to_owned()) };
        compile("check", lang, map).map(|_| ())
    }
}

/// The 1-based first line of each match of `config` in `source`.
fn matches(config: &RuleConfig<SupportLang>, lang: SupportLang, source: &str) -> Vec<u32> {
    let root = lang.ast_grep(source);
    let scan = CombinedScan::new(vec![config]);
    let result = scan.scan(&root, false);
    let mut lines: Vec<u32> = result
        .matches
        .into_iter()
        .flat_map(|(_, ms)| ms.into_iter().map(|m| u32::try_from(m.start_pos().line() + 1).unwrap_or(u32::MAX)))
        .collect();
    lines.sort_unstable();
    lines
}

/// Runs an `ast-grep` enforcement on the job's files.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, a: &AstGrep, grammar_name: &str) -> Done {
    if !a.where_.is_empty() {
        return Done::skipped(Skip::NeedsTypeService);
    }
    let Some(lang) = grammar(grammar_name) else {
        return Done::skipped(Skip::DoesNotCompile(format!("this Forge has no grammar {grammar_name}")));
    };
    let config = match compile(job.rule.id.as_str(), lang, &a.rule) {
        Ok(c) => c,
        Err(why) => return Done::skipped(Skip::DoesNotCompile(format!("the ast-grep rule does not compile: {why}"))),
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
                let Some(bytes) = read(&exec.root.join(f)) else { continue };
                for line in matches(&config, lang, &String::from_utf8_lossy(&bytes)) {
                    findings.push(super::finding_at(&job.rule.id, severity, f, Some(line), message.clone()));
                }
            }
            let found = super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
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

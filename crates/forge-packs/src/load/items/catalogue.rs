//! Catalogues (spec 05): scope, entry rule, reach, tests.

use serde_json::Value;

use super::{Env, patterns};
use crate::ids::CatalogueId;
use crate::issues::ptr;
use crate::load::{AstGrepCheck, Ctx, Found};
use crate::model::condition::Site;
use crate::model::items::{Catalogue, CatalogueCase, EntryRule, Scope, ScopeFiles, Scratch};
use crate::wire::catalogue as wk;

/// Whether `$<name>` (or `$$$<name>`) is written in the rule object (05.96).
fn names_metavariable(rule: &serde_json::Map<String, Value>, name: &str) -> bool {
    let text = Value::Object(rule.clone()).to_string();
    let var = format!("${name}");
    text.match_indices(&var)
        .any(|(i, _)| text[i + var.len()..].chars().next().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')))
}

pub(super) fn catalogue(
    id: CatalogueId,
    f: &Found,
    w: wk::CatalogueFile,
    env: &Env<'_>,
    ctx: &mut Ctx<'_>,
) -> Option<Catalogue> {
    let file = &f.file.file;
    let when = ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Catalogue);
    let language = ctx.resolve(&w.scope.language, file, "/scope/language".into());
    let files = match &w.scope.files {
        Some(list) => ScopeFiles::Matching(patterns(Some(list), file, "/scope/files".into(), ctx)),
        None => ScopeFiles::All,
    };
    let mut rule = serde_json::Map::new();
    rule.insert("rule".into(), Value::Object(w.entry.rule.clone()));
    if let Some(c) = &w.entry.constraints {
        rule.insert("constraints".into(), Value::Object(c.clone()));
    }
    match language.as_ref().and_then(|l| env.grammars.get(l).cloned().flatten()) {
        Some(grammar) => ctx.ast_grep_checks.push(AstGrepCheck {
            file: file.clone(),
            pointer: "/entry/rule".into(),
            grammar,
            rule: Value::Object(rule.clone()),
        }),
        None => ctx.issues.error(file, "/scope/language", "a catalogue needs a language with a grammar (05.96)"),
    }
    if !names_metavariable(&rule, &w.entry.name) {
        ctx.issues.error(file, "/entry/name", format!("${} is not a metavariable of entry.rule (05.96)", w.entry.name));
    }
    let tests =
        w.tests.into_iter().map(|c| CatalogueCase { files: c.files, at: c.at, lists: c.lists }).collect::<Vec<_>>();
    if tests.is_empty() {
        ctx.issues.error(file, ptr("/tests", 0), "a catalogue has at least one test case (05.106)");
    }
    Some(Catalogue {
        id,
        provenance: f.provenance(),
        description: w.description,
        scope: Scope { language, files, scratch: Scratch::Repository, unformatted: false },
        entry: EntryRule { rule, name: w.entry.name },
        reach: w.reach,
        when,
        tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| CatalogueId::parse(r).ok()).collect(),
    })
}

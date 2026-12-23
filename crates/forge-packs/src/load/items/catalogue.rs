//! Catalogues (spec 05): scope, entry rule, reach, tests.

use super::{Env, patterns};
use crate::ids::CatalogueId;
use crate::issues::ptr;
use crate::load::{Ctx, Found};
use crate::model::ast::AstRule;
use crate::model::condition::Site;
use crate::model::items::{Catalogue, CatalogueCase, EntryRule, Scope, ScopeFiles, Scratch};
use crate::wire::catalogue as wk;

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
    let Some(grammar) = language.as_ref().and_then(|l| env.grammars.get(l).cloned().flatten()) else {
        ctx.issues.error(file, "/scope/language", "a catalogue needs a language with a grammar (05.96)");
        return None;
    };
    let rule = AstRule::new(grammar, &w.entry.rule, w.entry.constraints.as_ref(), None);
    ctx.check_ast_rule(file, "/entry/rule".into(), &rule);
    if !rule.names(&w.entry.name) {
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

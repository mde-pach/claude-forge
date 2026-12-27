//! Catalogues (spec 05): scope, entry rule, reach, tests.

use super::{Env, patterns};
use crate::ids::CatalogueId;
use crate::load::{Ctx, Found};
use crate::model::ast::NAME;
use crate::model::items::{Catalogue, Scope, ScopeFiles, Scratch};
use crate::wire::catalogue as wk;

pub(super) fn catalogue(
    id: CatalogueId,
    f: &Found,
    w: wk::CatalogueFile,
    env: &Env<'_>,
    ctx: &mut Ctx<'_>,
) -> Option<Catalogue> {
    let file = &f.file.file;
    let language = ctx.resolve(&w.scope.language, file, "/scope/language".into());
    let files = match w.scope.files {
        Some(list) => ScopeFiles::Matching(patterns(Some(&list.into_vec()), file, "/scope/files".into(), ctx)),
        None => ScopeFiles::All,
    };
    let Some(grammar) = language.as_ref().and_then(|l| env.grammars.get(l).cloned().flatten()) else {
        ctx.issues.error(file, "/scope/language", "a catalogue needs a language with a grammar (05.96)");
        return None;
    };
    let entry = w.entry.compiled(&grammar);
    ctx.check_ast_rule(file, "/entry/rule".into(), &entry);
    if !entry.names(NAME) {
        ctx.issues.error(file, "/entry/rule", format!("${NAME} is in no pattern of it: it names an entry (05.96)"));
    }
    Some(Catalogue {
        id,
        provenance: f.provenance(),
        description: w.description,
        scope: Scope { language, files, scratch: Scratch::Repository, unformatted: false },
        entry,
        reach: w.reach,
        tests: w.tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| CatalogueId::parse(r).ok()).collect(),
    })
}

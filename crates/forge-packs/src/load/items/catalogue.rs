//! Catalogues (spec 05): scope, entry rule, reach, tests.

use super::Env;
use super::rule::reads;
use crate::ids::CatalogueId;
use crate::load::{Ctx, Found};
use crate::model::ast::NAME;
use crate::model::items::Catalogue;
use crate::wire::catalogue as wk;

pub(super) fn catalogue(
    id: CatalogueId,
    f: &Found,
    w: wk::CatalogueFile,
    env: &Env<'_>,
    ctx: &mut Ctx<'_>,
) -> Option<Catalogue> {
    let file = &f.file.file;
    let scope = reads(Some(&w.scope), file, ctx);
    let Some(grammar) = scope.language.as_ref().and_then(|l| env.grammars.get(l).cloned().flatten()) else {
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
        scope,
        entry,
        reach: w.reach,
        tests: w.tests,
        replaces: w.replaces.iter().flatten().filter_map(|r| CatalogueId::parse(r).ok()).collect(),
    })
}

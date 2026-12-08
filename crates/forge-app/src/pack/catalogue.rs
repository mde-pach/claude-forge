//! A catalogue's cases (05.106): the case's files written to a directory, the entries in reach of `at` listed.

use forge_check::catalogue::dir_of;
use forge_model::ports::WorkTree;
use forge_model::{NoRoleMemory, ProjectFacts, RepoFiles};
use forge_packs::ProjectConfig;
use forge_packs::model::items::{Catalogue, CatalogueCase};
use forge_tools::audit::Expect;

use super::files::write_files;
use super::{CaseLine, RuleCases};
use crate::catalogue::Here;
use crate::context::Context;

/// The entry names in reach of the case's `at`, in order.
fn names(
    ctx: &Context<'_>,
    rc: &RuleCases<'_>,
    catalogue: &Catalogue,
    case: &CatalogueCase,
    dir: &std::path::Path,
) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_files(dir, &case.files).map_err(|e| e.to_string())?;
    let repo = RepoFiles::new(case.files.keys().cloned().collect(), Box::new(WorkTree::new(dir)));
    let facts = ProjectFacts::gather(rc.catalog, &ProjectConfig::default(), ctx.registry, repo, &NoRoleMemory)
        .map_err(|e| e.to_string())?;
    let here = Here { facts: &facts, active: &|_| true };
    // `at` names a file (its directory is the reach's), or a directory when it ends with `/`.
    let from = case.at.strip_suffix('/').unwrap_or_else(|| dir_of(&case.at));
    let read = |p: &str| std::fs::read_to_string(dir.join(p)).ok();
    Ok(here.listing(catalogue, from, &[], &read)?.into_iter().map(|e| e.name).collect())
}

/// Every case of `catalogue`: it passes when the names listed are the case's `lists` (05.106).
pub(super) fn catalogue_cases(ctx: &Context<'_>, rc: &RuleCases<'_>, catalogue: &Catalogue) -> Vec<CaseLine> {
    let item = catalogue.id.to_string();
    catalogue
        .tests
        .iter()
        .enumerate()
        .map(|(i, case)| {
            let dir = rc.scratch.join(format!("{}-{i}", catalogue.id.as_str().replace('/', "-")));
            let result = names(ctx, rc, catalogue, case, &dir);
            let _ = std::fs::remove_dir_all(&dir);
            let (passed, detail) = match result {
                Ok(listed) => (
                    listed == case.lists,
                    format!("at {}: lists [{}], expected [{}]", case.at, listed.join(", "), case.lists.join(", ")),
                ),
                Err(e) => (false, e),
            };
            CaseLine { item: item.clone(), case: i, expect: Expect::Match, passed, detail, ms: 0 }
        })
        .collect()
}

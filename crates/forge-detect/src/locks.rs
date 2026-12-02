//! Resolved versions from the lock files at the repository root: they resolve the versions
//! of the root and of every workspace package. Which files, in which order, is data (`locks:`
//! in the packs' `ecosystem.yaml`); each is read by the reader it names, code of its ecosystem's
//! pack (`forge-ecosystems`), and the names are normalised as the ecosystem says.

use std::collections::BTreeMap;
use std::path::Path;

use forge_packs::ecosystem::Data;
use forge_packs::model::Ecosystem;

use crate::deps::Deps;

/// Versions by ecosystem from the root's lock files (`locks:` in the ecosystem data): each in
/// rank order, the first that resolves a package wins.
pub fn locked(repo: &Path, data: &Data) -> BTreeMap<Ecosystem, Deps> {
    let mut out: BTreeMap<Ecosystem, Deps> = BTreeMap::new();
    for l in &data.locks {
        let (Some(read), Ok(text)) = (
            forge_ecosystems::lock_reader(&l.reader),
            std::fs::read_to_string(repo.join(&l.path)),
        ) else {
            continue;
        };
        let names = forge_ecosystems::names(data.names(l.ecosystem.as_str()));
        let into = out.entry(l.ecosystem.clone()).or_default();
        for (k, v) in read(&text) {
            into.entry(names.normalise(&k)).or_insert(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_resolve_in_rank_order_with_the_ecosystems_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("uv.lock"),
            "[[package]]\nname = \"Django\"\nversion = \"5.1.2\"\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("poetry.lock"),
            "[[package]]\nname = \"django\"\nversion = \"4.0.0\"\n[[package]]\nname = \"Flask_Login\"\nversion = \"0.6.3\"\n",
        )
        .unwrap();
        let locked = locked(d.path(), forge_packs::ecosystem::builtin());
        let py = &locked[&Ecosystem::new("pypi")];
        assert_eq!(py["django"], "5.1.2");
        assert_eq!(py["flask-login"], "0.6.3");
    }
}

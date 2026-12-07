//! The dependencies a manifest's text declares (03.24), read by forge-model's one reader of dependency sources.
//! Runs read a manifest at two moments (now, and its base or turn-start copy), so they read texts, not the
//! project's facts: `lock-updated` (04.72).

use std::collections::BTreeMap;

use forge_model::EcosystemCode;
use forge_packs::Catalog;
use forge_packs::ids::EcosystemId;
use forge_packs::model::code::FormShape;

/// One declared dependency: its ecosystem and normalised name.
pub(crate) type DepKey = (EcosystemId, String);

/// Reads manifests by the catalog's dependency sources.
#[derive(Clone, Copy)]
pub(crate) struct Manifests<'a> {
    pub(crate) catalog: &'a Catalog,
    pub(crate) code: &'a (dyn EcosystemCode + Sync),
}

impl std::fmt::Debug for Manifests<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Manifests").finish_non_exhaustive()
    }
}

impl Manifests<'_> {
    /// A package name as the ecosystem named `ecosystem` compares it (03.27).
    pub(crate) fn normalise(&self, ecosystem: &str, name: &str) -> String {
        let eco = self.catalog.ecosystems();
        match eco.ecosystems.keys().find(|id| id.as_str() == ecosystem) {
            Some(id) => forge_model::normalise(eco, self.code, id, name),
            None => name.to_owned(),
        }
    }

    /// The dependencies `text`, the content of the manifest `name` (unit-relative), declares: by ecosystem and
    /// normalised name, each with its declared version as written. `None` when no source reads it or it does not
    /// parse.
    pub(crate) fn declared(&self, name: &str, text: &str) -> Option<BTreeMap<DepKey, String>> {
        let eco = self.catalog.ecosystems();
        let mut out = BTreeMap::new();
        let mut read_any = false;
        for source in eco.dependencies.iter().filter(|s| forge_model::reads_file(s, name)) {
            let value = source.format.parse(text).ok()?;
            read_any = true;
            // Within the file the last declaration of a name wins; across sources the first, unless the later
            // one replaces (03.24).
            let mut in_file = BTreeMap::new();
            for d in forge_model::declarations(eco, self.code, source, &value)
                .0
                .into_iter()
                .filter(|d| d.shape != FormShape::Pin)
            {
                in_file.insert((source.ecosystem.clone(), d.name), d.version.to_string());
            }
            for (key, version) in in_file {
                if source.replaces || !out.contains_key(&key) {
                    out.insert(key, version);
                }
            }
        }
        read_any.then_some(out)
    }
}

//! The dependencies a manifest's text declares (03.24), read by forge-model's one reader of dependency sources.
//! Runs read a manifest at two moments (now, and its base or turn-start copy), so they read texts, not the
//! project's facts: `lock-updated` (04.72), and what a check's request says of new dependencies (08 Formats).

use std::collections::BTreeMap;
use std::path::Path;

use forge_model::EcosystemCode;
use forge_packs::Catalog;
use forge_packs::ids::EcosystemId;
use forge_packs::model::code::FormShape;
use forge_sdk::action::{Change, NewDependency};

/// One declared dependency: its ecosystem and normalised name.
pub(crate) type DepKey = (EcosystemId, String);

/// Reads manifests by the catalog's dependency sources.
#[derive(Clone, Copy)]
pub(crate) struct Manifests<'a> {
    pub(crate) catalog: &'a Catalog,
    pub(crate) code: &'a dyn EcosystemCode,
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

    /// The packages each of `files` (relative to the unit at `unit`, absolute) the change touched declares now and did
    /// not at the base, in reading order, a name once.
    pub(crate) fn added(&self, unit: &Path, files: &[String], change: &Change) -> Vec<NewDependency> {
        let read = |file: &str, text: Option<String>| text.map(|t| self.packages(file, &t)).unwrap_or_default();
        let mut out: Vec<NewDependency> = Vec::new();
        for file in files.iter().filter(|f| change.is_changed(f)) {
            let before = read(file, change.text_at_base(unit, file));
            for d in read(file, change.text_now(unit, file)) {
                let same = |o: &NewDependency| o.ecosystem == d.ecosystem && o.name == d.name;
                if !before.iter().any(same) && !out.iter().any(|o| o.file == d.file && same(o)) {
                    out.push(d);
                }
            }
        }
        out
    }

    /// The packages `text`, the content of the manifest `file`, declares: not the package manager it pins, nor its
    /// language's version.
    fn packages(&self, file: &str, text: &str) -> Vec<NewDependency> {
        let eco = self.catalog.ecosystems();
        let sources = eco.dependencies.iter().filter(|s| forge_model::reads_file(s, file));
        let declared = sources.filter_map(|s| Some((s, s.format.parse(text).ok()?))).flat_map(|(source, value)| {
            let (found, _) = forge_model::declarations(eco, self.code, source, &value);
            found.into_iter().filter(|d| !matches!(d.shape, FormShape::Pin | FormShape::Value)).map(|d| NewDependency {
                ecosystem: source.ecosystem.to_string(),
                line: d.at.and_then(|(key, item)| source.format.line_of(text, &key, item)),
                name: d.name,
                written: d.written,
                value: d.value,
                file: file.to_owned(),
            })
        });
        declared.collect()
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

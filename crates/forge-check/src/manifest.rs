//! The dependencies a manifest's text declares (03.24), read as forge-model reads them: through the ecosystems'
//! dependency sources and their `form` code. Runs read a manifest at two moments (now, and its base or turn-start
//! copy), so they read texts, not the project's facts: `unless_new_dependency` (04.79) and `lock-updated` (04.72).

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob};
use forge_model::EcosystemCode;
use forge_model::ports::{Declared, FormEntry, FormInput};
use forge_packs::Catalog;
use forge_packs::ids::EcosystemId;
use forge_packs::model::code::FormShape;
use forge_packs::model::ecosystem::{DepSource, ManifestFormat};
use serde_json::Value;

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

/// Whether `name` (a path relative to its unit) is one of a source's files.
fn of_source(source: &DepSource, name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    source.files.iter().any(|f| {
        if f.contains(['*', '?', '[', '{']) {
            Glob::new(f, Dialect::FILES).is_ok_and(|g| g.is_match(name))
        } else {
            f == name || f == base
        }
    })
}

/// The value at a dotted key path (`*` every entry, `a|b` the first present), as forge-model navigates manifests.
fn navigate(doc: &Value, key: &str) -> Vec<Value> {
    let mut at: Vec<&Value> = vec![doc];
    let mut many = false;
    for seg in key.split('.') {
        let mut next = Vec::new();
        for v in &at {
            if seg == "*" {
                match v {
                    Value::Object(m) => next.extend(m.values()),
                    Value::Array(a) => next.extend(a.iter()),
                    _ => {}
                }
            } else if let Some(x) = seg.split('|').find_map(|k| v.get(k)) {
                next.push(x);
            }
        }
        many |= seg == "*";
        at = next;
    }
    if many { at.into_iter().cloned().collect() } else { at.into_iter().next().cloned().into_iter().collect() }
}

/// How a declared version reads in a message.
pub(crate) fn declared_text(d: &Declared) -> String {
    match d {
        Declared::Range(r) => r.to_string(),
        Declared::Exact(v) => v.to_string(),
        Declared::Unreadable => "an unreadable version".to_owned(),
    }
}

impl Manifests<'_> {
    /// The dependencies `text`, the content of the manifest `name` (unit-relative), declares: by ecosystem and
    /// normalised name, each with its declared version as written. `None` when no source reads it or it does not
    /// parse.
    pub(crate) fn declared(&self, name: &str, text: &str) -> Option<BTreeMap<DepKey, String>> {
        let eco = self.catalog.ecosystems();
        let mut out = BTreeMap::new();
        let mut read_any = false;
        for source in eco.dependencies.iter().filter(|s| of_source(s, name)) {
            let value = match source.format {
                ManifestFormat::Toml => forge_core::toml_doc::parse(text).ok()?,
                ManifestFormat::Json => serde_json::from_str(text).ok()?,
                ManifestFormat::Text => Value::String(text.to_owned()),
            };
            read_any = true;
            for read in &source.read {
                let inputs: Vec<Value> = match (&read.key, read.shape) {
                    (_, FormShape::Text) | (None, _) => vec![value.clone()],
                    (Some(key), _) => navigate(&value, key),
                };
                for input in inputs {
                    let input = match (&input, read.shape) {
                        (Value::String(t), FormShape::Text) => FormInput::Text(t),
                        (v, _) => FormInput::Value(v),
                    };
                    let Ok(entries) = self.code.read_form(&read.form, input) else {
                        continue;
                    };
                    for entry in entries {
                        let FormEntry::Dependency { name: written, version } = entry else {
                            continue;
                        };
                        if read.skip.contains(&written) {
                            continue;
                        }
                        let normalised = match eco.ecosystems.get(&source.ecosystem).and_then(|e| e.names.as_ref()) {
                            Some(names) => self.code.normalise(names, &written),
                            None => written.clone(),
                        };
                        out.insert((source.ecosystem.clone(), normalised), declared_text(&version));
                    }
                }
            }
        }
        read_any.then_some(out)
    }
}

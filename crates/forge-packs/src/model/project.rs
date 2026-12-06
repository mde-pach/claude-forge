//! The project's inputs (spec 07): `forge.yaml` and `.forge/personal/forge.yaml`, read against a [`Catalog`].
//!
//! A shape error (unknown key, wrong shape, invalid id, settings outside their pack's shape) refuses the file
//! (07.3, 07.20, 07.35). An id that is valid but names nothing loaded is not a shape error: it becomes a
//! [`ConfigNote`] and the entry is dropped (07.13).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::catalog::Catalog;
use crate::ids::{Decidable, PackId, RoleName, RuleId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::values::Globs;
use crate::wire::{self, Kind, Reader};

/// Who an item binds (spec 07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Everyone.
    Project,
    /// Each person who takes it.
    Personal,
    /// Nobody, with the reason.
    Off(String),
}

/// An accepted finding (07.29): `file`, `text` or both.
#[derive(Debug, Clone)]
pub enum AcceptMatch {
    /// Findings in files matching the glob.
    File(Globs),
    /// Findings with this message.
    Text(String),
    /// Both.
    FileAndText(Globs, String),
}

/// One `accept` entry.
#[derive(Debug, Clone)]
pub struct Accept {
    /// The rule.
    pub rule: RuleId,
    /// What it holds.
    pub matches: AcceptMatch,
    /// Why.
    pub reason: String,
}

/// A change to a role's patterns (07.34).
#[derive(Debug, Clone)]
pub enum RoleChange {
    /// Adds patterns.
    Add(Globs),
    /// Replaces them.
    Set(Globs),
}

/// A valid id that names nothing loaded (07.13): reported, and the entry read as absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigNote {
    /// The JSON pointer of the entry.
    pub pointer: String,
    /// What is wrong.
    pub message: String,
}

/// `forge.yaml`, read and checked against the catalog.
#[derive(Debug, Clone, Default)]
pub struct ProjectConfig {
    /// Packs activated everywhere (07.6).
    pub add: BTreeSet<PackId>,
    /// Packs deactivated everywhere (07.7).
    pub remove: BTreeSet<PackId>,
    /// Decisions by pack or item id.
    pub decisions: BTreeMap<Decidable, Decision>,
    /// Accepted findings.
    pub accept: Vec<Accept>,
    /// Role changes.
    pub roles: BTreeMap<RoleName, RoleChange>,
    /// Pack settings, each valid against its pack's shape.
    pub settings: BTreeMap<PackId, Value>,
    /// Entries dropped because their id names nothing loaded.
    pub notes: Vec<ConfigNote>,
}

/// `.forge/personal/forge.yaml`: the items this person takes.
#[derive(Debug, Clone, Default)]
pub struct PersonalConfig {
    /// The packs and items taken.
    pub takes: BTreeSet<Decidable>,
    /// Entries dropped because their id names nothing loaded.
    pub notes: Vec<ConfigNote>,
}

/// Reads YAML that may be absent or empty: comments only, or `null`, is no file (07.2).
fn read_value(file: &FileRef, bytes: &[u8], issues: &mut Issues) -> Option<Value> {
    let value = Reader::yaml(file, bytes, issues)?;
    Some(strip_nulls(value))
}

/// A key with an empty value is read as absent (07.2).
fn strip_nulls(value: Value) -> Value {
    match value {
        Value::Null => Value::Object(serde_json::Map::new()),
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}

impl ProjectConfig {
    /// Reads `forge.yaml`'s bytes (shown as `shown`) against the catalog.
    pub fn parse(catalog: &Catalog, shown: &str, bytes: &[u8]) -> Result<ProjectConfig, Issues> {
        let file = FileRef::new(Origin::Project, shown);
        let mut issues = Issues::default();
        let mut reader = Reader::default();
        let Some(value) = read_value(&file, bytes, &mut issues) else {
            return Err(issues);
        };
        let Some(wire) = reader.value::<wire::project::ProjectFile>(Kind::Project, &file, value, &mut issues) else {
            return Err(issues);
        };
        let mut out = ProjectConfig::default();

        if let Some(packs) = wire.packs {
            for (field, list, set) in [("add", packs.add, &mut out.add), ("remove", packs.remove, &mut out.remove)] {
                for (i, id) in list.unwrap_or_default().into_iter().enumerate() {
                    let pointer = ptr(&ptr("/packs", field), i);
                    match PackId::parse(&id) {
                        Err(e) => issues.error(&file, pointer, e.to_string()),
                        Ok(id) if catalog.pack(&id).is_none() => {
                            out.notes.push(ConfigNote { pointer, message: format!("no pack {id} is loaded") });
                        }
                        Ok(id) => {
                            set.insert(id);
                        }
                    }
                }
            }
            for id in out.add.intersection(&out.remove) {
                issues.error(&file, "/packs", format!("{id} is both added and removed"));
            }
        }

        for (key, decision) in wire.decisions.unwrap_or_default() {
            let pointer = ptr("/decisions", &key);
            let decision = match decision {
                wire::project::Decision::Word(wire::project::DecisionWord::Project) => Decision::Project,
                wire::project::Decision::Word(wire::project::DecisionWord::Personal) => Decision::Personal,
                wire::project::Decision::Off(off) if off.off.trim().is_empty() => {
                    issues.error(&file, ptr(&pointer, "off"), "the reason is empty");
                    continue;
                }
                wire::project::Decision::Off(off) => Decision::Off(off.off),
            };
            match catalog.decidable(&key) {
                Ok(Some(id)) => {
                    out.decisions.insert(id, decision);
                }
                Ok(None) => out.notes.push(ConfigNote { pointer, message: format!("no pack or item {key} is loaded") }),
                Err(e) => issues.error(&file, pointer, e),
            }
        }

        for (i, entry) in wire.accept.unwrap_or_default().into_iter().enumerate() {
            let pointer = ptr("/accept", i);
            if entry.reason.trim().is_empty() {
                issues.error(&file, ptr(&pointer, "reason"), "the reason is empty");
                continue;
            }
            if entry.file.is_none() && entry.text.is_none() {
                issues.error(&file, pointer, "give file, text or both");
                continue;
            }
            let rule = match RuleId::parse(&entry.rule) {
                Ok(r) => r,
                Err(e) => {
                    issues.error(&file, ptr(&pointer, "rule"), e.to_string());
                    continue;
                }
            };
            if catalog.rule(&rule).is_none() {
                let is_pack = PackId::parse(rule.as_str()).ok().is_some_and(|p| catalog.pack(&p).is_some());
                let message = if is_pack {
                    format!("{rule} is a pack: accept names a rule")
                } else {
                    format!("no rule {rule} is loaded")
                };
                out.notes.push(ConfigNote { pointer: ptr(&pointer, "rule"), message });
                continue;
            }
            let file_globs = match entry.file {
                Some(g) => match crate::load::globs::files(&[g]) {
                    Ok(g) => Some(g),
                    Err(e) => {
                        issues.error(&file, ptr(&pointer, "file"), e);
                        continue;
                    }
                },
                None => None,
            };
            let matches = match (file_globs, entry.text) {
                (Some(g), Some(t)) => AcceptMatch::FileAndText(g, t),
                (Some(g), None) => AcceptMatch::File(g),
                (None, Some(t)) => AcceptMatch::Text(t),
                (None, None) => continue,
            };
            out.accept.push(Accept { rule, matches, reason: entry.reason });
        }

        for (name, change) in wire.roles.unwrap_or_default() {
            let pointer = ptr("/roles", &name);
            let role = match RoleName::parse(&name) {
                Ok(r) => r,
                Err(e) => {
                    issues.error(&file, pointer, e.to_string());
                    continue;
                }
            };
            if catalog.role(&role).is_none() {
                out.notes.push(ConfigNote { pointer, message: format!("no role {role} is loaded") });
                continue;
            }
            let (field, list, set) = match (change.add, change.set) {
                (Some(a), None) => ("add", a, false),
                (None, Some(s)) => ("set", s, true),
                _ => {
                    issues.error(&file, pointer, "give add or set, not both");
                    continue;
                }
            };
            match crate::load::globs::files(&list) {
                Ok(g) => {
                    out.roles.insert(role, if set { RoleChange::Set(g) } else { RoleChange::Add(g) });
                }
                Err(e) => issues.error(&file, ptr(&pointer, field), e),
            }
        }

        for (key, section) in wire.settings.unwrap_or_default() {
            let pointer = ptr("/settings", &key);
            let id = match PackId::parse(&key) {
                Ok(id) => id,
                Err(e) => {
                    issues.error(&file, pointer, e.to_string());
                    continue;
                }
            };
            let Some(pack) = catalog.pack(&id) else {
                out.notes.push(ConfigNote { pointer, message: format!("no pack {id} is loaded") });
                continue;
            };
            let Some(shape) = &pack.settings else {
                issues.error(&file, pointer, format!("the pack {id} declares no settings"));
                continue;
            };
            match jsonschema::validator_for(shape.schema()) {
                Ok(v) => {
                    let mut ok = true;
                    for (at, message) in crate::wire::schema_errors(&v, &section) {
                        ok = false;
                        issues.error(&file, format!("{pointer}{at}"), message);
                    }
                    if ok {
                        out.settings.insert(id, section);
                    }
                }
                Err(e) => issues.error(&file, pointer, format!("the pack's settings shape does not compile: {e}")),
            }
        }

        if issues.has_errors() { Err(issues) } else { Ok(out) }
    }
}

impl PersonalConfig {
    /// Reads the personal file's bytes (shown as `shown`) against the catalog.
    pub fn parse(catalog: &Catalog, shown: &str, bytes: &[u8]) -> Result<PersonalConfig, Issues> {
        let file = FileRef::new(Origin::Project, shown);
        let mut issues = Issues::default();
        let Some(value) = read_value(&file, bytes, &mut issues) else {
            return Err(issues);
        };
        // Any value other than `personal` gets the one message 07.20 gives.
        if let Some(Value::Object(decisions)) = value.get("decisions") {
            for (key, v) in decisions {
                if v.as_str() != Some("personal") {
                    issues.error(&file, ptr("/decisions", key), "only personal is decided here");
                }
            }
        }
        if let Value::Object(map) = &value {
            for key in map.keys().filter(|k| *k != "decisions") {
                issues.error(&file, ptr("", key), "only personal is decided here");
            }
        }
        if issues.has_errors() {
            return Err(issues);
        }
        let mut reader = Reader::default();
        let Some(wire) = reader.value::<wire::project::PersonalFile>(Kind::Personal, &file, value, &mut issues) else {
            return Err(issues);
        };
        let mut out = PersonalConfig::default();
        for key in wire.decisions.unwrap_or_default().into_keys() {
            let pointer = ptr("/decisions", &key);
            match catalog.decidable(&key) {
                Ok(Some(id)) => {
                    out.takes.insert(id);
                }
                Ok(None) => out.notes.push(ConfigNote { pointer, message: format!("no pack or item {key} is loaded") }),
                Err(e) => issues.error(&file, pointer, e),
            }
        }
        if issues.has_errors() { Err(issues) } else { Ok(out) }
    }
}

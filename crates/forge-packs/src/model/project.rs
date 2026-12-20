//! The project's inputs (spec 07): `forge.yaml` and `.forge/personal/forge.yaml`, read against a [`Catalog`].
//!
//! A shape error (unknown key, wrong shape, invalid id, settings outside their pack's shape) refuses the file
//! (07.3, 07.20, 07.35). An id that is valid but names nothing loaded is not a shape error: it becomes a
//! [`ConfigNote`] and the entry is dropped (07.13).

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::catalog::Catalog;
use crate::ids::{Decidable, PackId, RoleName, RuleId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::values::Globs;
use crate::wire::{self, Kind, Reader};

/// Who an item binds (spec 07): `project`, `personal`, or `{off: <reason>}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Decision {
    /// Everyone.
    Project,
    /// Each person who takes it.
    Personal,
    /// Nobody, with the reason.
    Off(String),
}

/// One `accept` entry.
#[derive(Debug, Clone)]
pub struct Accept {
    /// The rule.
    pub rule: RuleId,
    /// Findings in files matching the glob; absent: any file.
    pub file: Option<Globs>,
    /// Findings with this message; absent: any message. `file`, `text` or both are given (07.29).
    pub text: Option<String>,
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

/// A project file being parsed: each section's entries, one function each.
struct Parsing<'a> {
    catalog: &'a Catalog,
    file: &'a FileRef,
    issues: Issues,
    out: ProjectConfig,
}

impl Parsing<'_> {
    /// A note where the file names what no pack loaded.
    fn note(&mut self, pointer: String, message: String) {
        self.out.notes.push(ConfigNote { pointer, message });
    }

    /// `packs`: the packs added and removed, loaded, and not both.
    fn packs(&mut self, packs: wire::project::Packs) {
        let lists = [("add", packs.add), ("remove", packs.remove)];
        let entries =
            lists.into_iter().flat_map(|(f, l)| l.unwrap_or_default().into_iter().enumerate().map(move |e| (f, e)));
        for (field, (i, id)) in entries {
            let pointer = ptr(&ptr("/packs", field), i);
            match PackId::parse(&id) {
                Err(e) => self.issues.error(self.file, pointer, e.to_string()),
                Ok(id) if self.catalog.pack(&id).is_none() => self.note(pointer, format!("no pack {id} is loaded")),
                Ok(id) if field == "add" => {
                    self.out.add.insert(id);
                }
                Ok(id) => {
                    self.out.remove.insert(id);
                }
            }
        }
        for id in self.out.add.intersection(&self.out.remove) {
            self.issues.error(self.file, "/packs", format!("{id} is both added and removed"));
        }
    }

    /// One decision: a word, or `off` with a reason, about something the catalog lets the project decide; a setup's
    /// own entry of `personal` is refused (07.19).
    fn decision(&mut self, key: &str, decision: Decision) {
        let pointer = ptr("/decisions", key);
        if matches!(&decision, Decision::Off(off) if off.trim().is_empty()) {
            return self.issues.error(self.file, ptr(&pointer, "off"), "the reason is empty");
        }
        match self.catalog.decidable(key) {
            // 07.19: a setup binds the project or nobody.
            Ok(Some(Decidable::Setup(_))) if decision == Decision::Personal => {
                self.issues.error(self.file, pointer, "a setup is decided project or off, never personal");
            }
            Ok(Some(id)) => {
                self.out.decisions.insert(id, decision);
            }
            Ok(None) => self.note(pointer, format!("no pack or item {key} is loaded")),
            Err(e) => self.issues.error(self.file, pointer, e),
        }
    }

    /// One accept entry: a reason, a loaded rule, and a file glob, a text or both.
    fn accept(&mut self, pointer: String, entry: wire::project::Accept) {
        if entry.reason.trim().is_empty() {
            self.issues.error(self.file, ptr(&pointer, "reason"), "the reason is empty");
            return;
        }
        if entry.file.is_none() && entry.text.is_none() {
            self.issues.error(self.file, pointer, "give file, text or both");
            return;
        }
        let Some(rule) = self.accepted_rule(ptr(&pointer, "rule"), &entry.rule) else { return };
        match entry.file.map(|g| crate::load::globs::files(&[g])).transpose() {
            Ok(file) => self.out.accept.push(Accept { rule, file, text: entry.text, reason: entry.reason }),
            Err(e) => self.issues.error(self.file, ptr(&pointer, "file"), e),
        }
    }

    /// The loaded rule an accept entry names at `pointer`.
    fn accepted_rule(&mut self, pointer: String, rule: &str) -> Option<RuleId> {
        let rule =
            RuleId::parse(rule).map_err(|e| self.issues.error(self.file, pointer.clone(), e.to_string())).ok()?;
        if self.catalog.rule(&rule).is_some() {
            return Some(rule);
        }
        let is_pack = PackId::parse(rule.as_str()).ok().is_some_and(|p| self.catalog.pack(&p).is_some());
        let message = if is_pack {
            format!("{rule} is a pack: accept names a rule")
        } else {
            format!("no rule {rule} is loaded")
        };
        self.note(pointer, message);
        None
    }

    /// One role change: of a loaded role, `add` or `set`, not both.
    fn role(&mut self, name: &str, change: wire::project::RoleChange) {
        let pointer = ptr("/roles", name);
        let role = match RoleName::parse(name) {
            Ok(r) => r,
            Err(e) => return self.issues.error(self.file, pointer, e.to_string()),
        };
        if self.catalog.role(&role).is_none() {
            return self.note(pointer, format!("no role {role} is loaded"));
        }
        let (field, list, set) = match (change.add, change.set) {
            (Some(a), None) => ("add", a, false),
            (None, Some(s)) => ("set", s, true),
            _ => return self.issues.error(self.file, pointer, "give add or set, not both"),
        };
        match crate::load::globs::files(&list) {
            Ok(g) => {
                self.out.roles.insert(role, if set { RoleChange::Set(g) } else { RoleChange::Add(g) });
            }
            Err(e) => self.issues.error(self.file, ptr(&pointer, field), e),
        }
    }

    /// One pack's settings: of a loaded pack that declares settings, valid against their shape.
    fn settings(&mut self, key: &str, section: Value) {
        let pointer = ptr("/settings", key);
        let id = match PackId::parse(key) {
            Ok(id) => id,
            Err(e) => return self.issues.error(self.file, pointer, e.to_string()),
        };
        let Some(pack) = self.catalog.pack(&id) else {
            return self.note(pointer, format!("no pack {id} is loaded"));
        };
        let Some(shape) = &pack.settings else {
            return self.issues.error(self.file, pointer, format!("the pack {id} declares no settings"));
        };
        let validator = match jsonschema::validator_for(shape.schema()) {
            Ok(v) => v,
            Err(e) => {
                return self.issues.error(
                    self.file,
                    pointer,
                    format!("the pack's settings shape does not compile: {e}"),
                );
            }
        };
        let errors = crate::wire::schema_errors(&validator, &section);
        if errors.is_empty() {
            self.out.settings.insert(id, section);
        }
        for (at, message) in errors {
            self.issues.error(self.file, format!("{pointer}{at}"), message);
        }
    }
}

impl ProjectConfig {
    /// Reads `forge.yaml`'s bytes (shown as `shown`) against the catalog.
    pub fn parse(catalog: &Catalog, shown: &str, bytes: &[u8]) -> Result<ProjectConfig, Issues> {
        let file = FileRef::new(Origin::Project, shown);
        let mut issues = Issues::default();
        let Some(value) = read_value(&file, bytes, &mut issues) else {
            return Err(issues);
        };
        let Some(wire) =
            Reader::default().value::<wire::project::ProjectFile>(Kind::Project, &file, value, &mut issues)
        else {
            return Err(issues);
        };
        let mut p = Parsing { catalog, file: &file, issues, out: ProjectConfig::default() };
        if let Some(packs) = wire.packs {
            p.packs(packs);
        }
        for (key, decision) in wire.decisions.unwrap_or_default() {
            p.decision(&key, decision);
        }
        for (i, entry) in wire.accept.unwrap_or_default().into_iter().enumerate() {
            p.accept(ptr("/accept", i), entry);
        }
        for (name, change) in wire.roles.unwrap_or_default() {
            p.role(&name, change);
        }
        for (key, section) in wire.settings.unwrap_or_default() {
            p.settings(&key, section);
        }
        if p.issues.has_errors() { Err(p.issues) } else { Ok(p.out) }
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

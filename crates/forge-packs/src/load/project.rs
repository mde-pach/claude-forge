//! The project's inputs (spec 07), read and checked against a loaded [`Catalog`].

use serde_json::Value;

use crate::catalog::Catalog;
use crate::ids::{Decidable, PackId, RoleName, RuleId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::load::globs;
use crate::model::project::{
    Accept, ConfigNote, Decision, PersonalConfig, PersonalDecision, ProjectConfig, RoleChange,
};
use crate::wire::{self, Kind, Reader, shape::Shape};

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
        if entry.files.is_none() && entry.text.is_none() {
            self.issues.error(self.file, pointer, "give files, text or both");
            return;
        }
        let Some(rule) = self.accepted_rule(ptr(&pointer, "rule"), &entry.rule) else { return };
        match entry.files.map(|g| globs::files(g.as_slice())).transpose() {
            Ok(files) => self.out.accept.push(Accept { rule, files, text: entry.text, reason: entry.reason }),
            Err(e) => self.issues.error(self.file, ptr(&pointer, "files"), e.why),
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
        match globs::files(&list) {
            Ok(g) => {
                self.out.roles.insert(role, if set { RoleChange::Set(g) } else { RoleChange::Add(g) });
            }
            Err(e) => self.issues.error(self.file, ptr(&ptr(&pointer, field), e.index), e.why),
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
        let Some(settings) = &pack.settings else {
            return self.issues.error(self.file, pointer, format!("the pack {id} declares no settings"));
        };
        let shape = match Shape::new(settings.schema().clone()) {
            Ok(v) => v,
            Err(e) => {
                return self.issues.error(
                    self.file,
                    pointer,
                    format!("the pack's settings shape does not compile: {e}"),
                );
            }
        };
        let errors = shape.errors(&section);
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
        let read = read_value(&file, bytes, &mut issues).and_then(|value| {
            Reader::default().value::<wire::project::ProjectFile>(Kind::Project, &file, &value, &mut issues)
        });
        let Some(wire) = read else { return Err(issues) };
        let mut p = Parsing { catalog, file: &file, issues, out: ProjectConfig::default() };
        p.packs(wire.packs.unwrap_or_default());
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

/// The refusal of anything the personal file does not decide (07.20).
const ONLY_PERSONAL: &str = "only personal and off are decided here";

/// What the personal file decides alone: anything but `personal` and `{off: …}` gets the one message 07.20 gives.
fn check_personal(value: &Value, file: &FileRef, issues: &mut Issues) {
    let is_personal = |v: &Value| v.as_str() == Some("personal") || v.get("off").is_some();
    let decisions = value.get("decisions").and_then(Value::as_object).into_iter().flatten();
    for (key, _) in decisions.filter(|(_, v)| !is_personal(v)) {
        issues.error(file, ptr("/decisions", key), ONLY_PERSONAL);
    }
    for (key, _) in value.as_object().into_iter().flatten().filter(|(k, _)| *k != "decisions") {
        issues.error(file, ptr("", key), ONLY_PERSONAL);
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
        check_personal(&value, &file, &mut issues);
        if issues.has_errors() {
            return Err(issues);
        }
        let mut reader = Reader::default();
        let Some(wire) = reader.value::<wire::project::PersonalFile>(Kind::Personal, &file, &value, &mut issues) else {
            return Err(issues);
        };
        let mut out = PersonalConfig::default();
        for (key, decision) in wire.decisions.unwrap_or_default() {
            let pointer = ptr("/decisions", &key);
            if matches!(&decision, PersonalDecision::Off(reason) if reason.trim().is_empty()) {
                issues.error(&file, ptr(&pointer, "off"), "the reason is empty");
                continue;
            }
            match catalog.decidable(&key) {
                Ok(Some(id)) => {
                    out.decisions.insert(id, decision);
                }
                Ok(None) => out.notes.push(ConfigNote { pointer, message: format!("no pack or item {key} is loaded") }),
                Err(e) => issues.error(&file, pointer, e),
            }
        }
        if issues.has_errors() { Err(issues) } else { Ok(out) }
    }
}

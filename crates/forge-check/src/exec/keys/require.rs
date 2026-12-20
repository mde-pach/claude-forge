//! The requirements (04.53, 04.128): asked of each file now and at its base; what fails now and did not at the
//! base, or fails in a file the change created, is the change's.

use std::collections::BTreeSet;

use forge_core::output::{Finding, Location};
use forge_core::version::Version;
use forge_packs::model::keys::{Pick, Presence, Requirement, VersionAtLeast};
use serde_json::Value;

use super::ops::{self, Assertion, Failing, Hit, Loaded};
use super::{COOLDOWN_SECONDS, Eval, Place, Side, precondition};

impl Eval<'_> {
    pub(super) fn require(&mut self, index: usize, a: &Assertion<'_>, req: &Requirement, files: &[(String, Place)]) {
        let tree = self.tree;
        let first = self.keys.pick == Pick::First && a.k.file.is_none();
        let now = self.fails((a, req), files, Side::Now, first);
        let base = if tree.whole() { Vec::new() } else { self.fails((a, req), files, Side::Base, first) };
        let key = |f: &(String, String, Finding)| format!("{index}\0{}\0{}", if first { "" } else { &f.0 }, f.1);
        let before: BTreeSet<String> = base.iter().map(key).collect();
        for f in &now {
            let placed = f.2.location.as_ref().map_or("", |l| l.path.as_str());
            if tree.whole() || tree.exec.coverage.created(placed) || !before.contains(&key(f)) {
                self.out.findings.push(f.2.clone());
            }
        }
    }

    /// What fails on a side: (file, what, the finding).
    fn fails(
        &mut self,
        (a, req): (&Assertion<'_>, &Requirement),
        files: &[(String, Place)],
        side: Side,
        first: bool,
    ) -> Vec<(String, String, Finding)> {
        let tree = self.tree;
        let loaded: Vec<Loaded> = if first {
            self.picked(files, side).into_iter().collect()
        } else {
            files.iter().map(|(f, p)| tree.load(side, f, p)).collect()
        };
        let mut out = Vec::new();
        for l in loaded {
            if l.error.is_some() {
                if side == Side::Now && tree.read(Side::Base, &l.path) != l.text {
                    self.unparsed(&l);
                }
                continue;
            }
            // an absent file has none of its settings
            let doc = l.doc.clone().unwrap_or(Value::Null);
            if !precondition(a.k, &doc) {
                continue;
            }
            for (what, h, other) in self.required((a, req), side, &doc, &l) {
                out.push((l.path.clone(), what, self.placed(a, &l, &h, other)));
            }
        }
        out
    }

    /// What a requirement finds failing in a file read on `side` (`doc`: its settings).
    fn required(
        &mut self,
        (a, req): (&Assertion<'_>, &Requirement),
        side: Side,
        doc: &Value,
        l: &Loaded,
    ) -> Vec<Failing> {
        let tree = self.tree;
        match req {
            Requirement::Present(p) => ops::presence(a, *p == Presence::Required, doc, l),
            Requirement::AtLeast(p) => ops::at_least(a, p, doc, l, COOLDOWN_SECONDS),
            Requirement::VersionAtLeast(p) => {
                let want = self.wanted_version(a, p);
                want.map(|want| ops::version_at_least(a, p, &want, doc, l)).unwrap_or_default()
            }
            Requirement::ContainsAny(values) => ops::contains_any(a, values, doc, l),
            Requirement::Satisfies { file, key } if l.text.is_some() => {
                ops::satisfies(a, (file, key), doc, l, tree.document(side, file).as_ref())
            }
            Requirement::Satisfies { .. } => Vec::new(),
            Requirement::InSet(set) => ops::in_set(a, doc, l, &ops::set_names(set, &tree.set_documents(side, set))),
            Requirement::SameMajor { with } => {
                let (h, notes) = ops::same_major(a, with.as_deref(), doc, l);
                if side == Side::Now {
                    self.out.notes.extend(notes);
                }
                h
            }
        }
    }

    /// The finding of a failing hit: one about two files (`other`) is placed in the one the change touched.
    fn placed(&self, a: &Assertion<'_>, l: &Loaded, h: &Hit, other: Option<String>) -> Finding {
        let mut f = self.finding(a, l, h);
        let changed = |p: &str| self.tree.exec.coverage.is_changed(p);
        if let Some(o) = other.map(|o| self.tree.repo(&o))
            && !changed(&l.path)
            && changed(&o)
        {
            f.location = Some(Location::file(o));
        }
        f
    }

    /// The version a `version-at-least` holds values to: its `version`, else the setup action's value of its key
    /// read through its `pattern` (04.54).
    fn wanted_version(&mut self, a: &Assertion<'_>, p: &VersionAtLeast) -> Option<Version> {
        if let Some(v) = &p.version {
            return Some(v.clone());
        }
        let raw = self.setup.get(&a.keys.first()?.first().literal()?)?;
        let value = raw.trim().strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(raw.trim());
        match &p.pattern {
            Some(re) => re
                .regex()
                .captures(value)
                .ok()?
                .and_then(|c| c.get(1).or_else(|| c.get(0)))
                .and_then(|m| Version::read(m.as_str())),
            _ => Version::read(value),
        }
    }
}

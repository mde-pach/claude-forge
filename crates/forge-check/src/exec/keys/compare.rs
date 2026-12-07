//! The comparisons (04.51, 04.52): each changed file compared with its base copy.

use forge_core::output::Finding;
use forge_packs::model::keys::{Absent, Comparison, Pick};
use serde_json::{Map, Value};

use super::ops::{self, Assertion, Hit, Loaded, Way};
use super::{Eval, Place, Side, precondition};

/// A changed file compared: its base and its copy now, each with its settings.
type Compared = (Loaded, Loaded, Value, Value);

impl Eval<'_> {
    pub(super) fn compare(&mut self, a: &Assertion<'_>, op: &Comparison, files: &[(String, Place)]) {
        let sides = self.sides(files);
        if matches!(op, Comparison::NoRemovedEntries) {
            return self.no_removed_entries(a, &sides);
        }
        for (b, n, bd, nd) in &sides {
            for h in compared(a, op, (bd, nd), (b, n)) {
                let f = self.finding(a, n, &h);
                self.out.findings.push(f);
            }
        }
    }

    /// The changed files a comparison reads (with `pick: first`, the file each side picks) and their settings.
    fn sides(&mut self, files: &[(String, Place)]) -> Vec<Compared> {
        let tree = self.tree;
        let pairs: Vec<(Loaded, Loaded)> = if self.keys.pick == Pick::First {
            let picked = self.picked(files, Side::Base).zip(self.picked(files, Side::Now));
            picked.filter(|(_, n)| tree.exec.coverage.is_changed(&n.path)).into_iter().collect()
        } else {
            let changed = files.iter().filter(|(f, _)| tree.exec.coverage.is_changed(f));
            changed.map(|(f, p)| (tree.load(Side::Base, f, p), tree.load(Side::Now, f, p))).collect()
        };
        pairs
            .into_iter()
            .filter_map(|(b, n)| {
                let (bd, nd) = self.docs(&b, &n)?;
                Some((b, n, bd, nd))
            })
            .collect()
    }

    /// Both sides' settings: none when the base does not parse, the file no longer does (said), or it is missing
    /// on a side and not read as empty (`absent: empty`).
    fn docs(&mut self, b: &Loaded, n: &Loaded) -> Option<(Value, Value)> {
        if b.error.is_some() {
            return None;
        }
        if n.error.is_some() {
            self.unparsed(n);
            return None;
        }
        let empty = self.keys.absent == Some(Absent::Empty);
        let doc = |l: &Loaded| match &l.text {
            None if empty => Some(Value::Object(Map::new())),
            None => None,
            Some(_) => l.doc.clone(),
        };
        Some((doc(b)?, doc(n)?))
    }

    /// `no-removed-entries`: what each file's base had and it has not now, unless the entry moved to another file
    /// of the enforcement.
    fn no_removed_entries(&mut self, a: &Assertion<'_>, sides: &[Compared]) {
        let entry = |h: &Hit| h.vars.get("entry").cloned().unwrap_or_default();
        let mut removed: Vec<(usize, Finding, String)> = Vec::new();
        let mut added: Vec<(usize, String)> = Vec::new();
        for (fi, (b, n, bd, nd)) in sides.iter().enumerate() {
            // the precondition holds on each side for its own entries
            if precondition(a.k, nd) {
                added.extend(ops::entries_hits(a, (bd, nd), n, None).iter().map(|h| (fi, entry(h))));
            }
            if !precondition(a.k, bd) {
                continue;
            }
            for h in ops::entries_hits(a, (nd, bd), b, None) {
                // what was removed is said about the file as it is, not at a line of it
                let mut f = self.finding(a, b, &h);
                if let Some(loc) = &mut f.location {
                    loc.position = None;
                }
                removed.push((fi, f, entry(&h)));
            }
        }
        for (fi, f, entry) in removed {
            match added.iter().position(|(g, e)| *g != fi && *e == entry) {
                Some(i) => {
                    added.remove(i);
                }
                None => self.out.findings.push(f),
            }
        }
    }
}

/// What a comparison other than `no-removed-entries` finds: the precondition holds on the side it watches.
fn compared(a: &Assertion<'_>, op: &Comparison, (bd, nd): (&Value, &Value), (b, n): (&Loaded, &Loaded)) -> Vec<Hit> {
    let (on_base, on_now) = (precondition(a.k, bd), precondition(a.k, nd));
    match op {
        Comparison::NoNewEntries(p) if on_now => ops::entries_hits(a, (bd, nd), n, Some(p)),
        Comparison::CoverageByPrefix(by) if on_base => ops::coverage(a, by, bd, nd, b),
        Comparison::StaysOn(sw) if on_base => ops::switched(a, sw, (bd, nd), (b, n), Way::StaysOn),
        Comparison::StaysOff(sw) if on_now => ops::switched(a, sw, (bd, nd), (b, n), Way::StaysOff),
        Comparison::Unchanged => ops::unchanged(a, (bd, nd), (b, n)),
        Comparison::NoLoosen(lo) => ops::loosened(a, lo, (bd, nd), (b, n)),
        Comparison::NoNewEntries(_)
        | Comparison::NoRemovedEntries
        | Comparison::CoverageByPrefix(_)
        | Comparison::StaysOn(_)
        | Comparison::StaysOff(_) => Vec::new(),
    }
}

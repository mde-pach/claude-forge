//! `immutable` (04.61): files the base had that the change may not modify or delete.

use forge_packs::model::files::{Changed, Immutable};

use super::sets::Sel;
use super::{Said, Tree};

/// Files the base had that the change modified or deleted (04.61).
pub(super) fn immutable(tree: &Tree<'_>, m: &Immutable) -> Vec<Said> {
    let sel = Sel::new(tree, &m.set);
    // Whether two texts of a file are the same, as `compare` reads them.
    let same = |f: &str, was: &str, now: &str| match &sel.compare {
        Some(l) => l.read(f, Some(was)) == l.read(f, Some(now)),
        None => was == now,
    };
    let mut out = Vec::new();
    for f in tree.changed().iter().filter(|f| sel.has(tree, f) && tree.in_base(f)) {
        let Some(was) = tree.base(f).filter(|was| sel.test(Some(was)).is_some()) else {
            continue;
        };
        let what = match tree.now(f) {
            None => "deleted",
            Some(now) if !same(f, &was, &now) => "modified",
            Some(_) => continue,
        };
        let message = tree.say(&m.says, |hole| match hole {
            Changed::File => tree.repo(f).into(),
            Changed::What => what.into(),
        });
        out.push(Said { at: Some(f.clone()), line: None, message });
    }
    out
}

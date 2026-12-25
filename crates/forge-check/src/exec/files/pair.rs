//! `pair` (04.58–04.60): a changed file of a set comes with the files its needs name, or its companion.

use std::collections::BTreeMap;

use forge_packs::model::files::{
    Companion, CompanionPath, Group, Need, NoCompanion, OfGroup, Pair, PairFile, PairGroup, PairOnce, PairSays,
    Unmatched,
};

use super::sets::{Sel, dir_of, few, join, key_value, matches, path_of};
use super::{Said, Tree};

/// A group missing a need: its directory, its changed files, the value a need's key has now.
type Missing = (String, Vec<String>, Option<String>);

/// A pair (04.58–04.60).
pub(super) fn pair(tree: &Tree<'_>, p: &Pair) -> Vec<Said> {
    let sel = Sel::new(tree, &p.changed);
    let judged = |f: &&String| {
        let text = tree.now(f).or_else(|| tree.base(f));
        sel.test(text.as_deref()).is_some() && sel.differs(tree, f)
    };
    let changed: Vec<String> = tree
        .changed()
        .iter()
        .filter(|f| sel.has(tree, f) && (p.deleted || tree.exists(f)))
        .filter(judged)
        .cloned()
        .collect();
    if changed.is_empty() || unheld_role(tree, &p.needs) {
        return Vec::new();
    }
    let mut missing: Vec<Missing> = Vec::new();
    for (dir, files) in groups(tree, p.group.as_ref(), changed) {
        let (held, value) = needs_hold(tree, &p.needs, &dir);
        if !held {
            missing.push((dir, files, value));
        }
    }
    if missing.is_empty() {
        return Vec::new();
    }
    condition(tree, p).map(|cond| report(tree, &p.says, &missing, &cond)).unwrap_or_default()
}

/// Whether a need is a set whose roles hold no files here: the pair then asserts nothing (04.58).
fn unheld_role(tree: &Tree<'_>, needs: &[Need]) -> bool {
    needs.iter().any(|n| matches!(n, Need::File { set, .. } if !Sel::of_group(tree, set, "").holds_any(tree)))
}

/// The groups: each directory holding `nearest`, or the whole change.
fn groups(tree: &Tree<'_>, group: Option<&Group>, changed: Vec<String>) -> BTreeMap<String, Vec<String>> {
    let Some(g) = group else {
        return BTreeMap::from([(String::new(), changed)]);
    };
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in changed {
        if let Some(d) = group_of(tree, g, &f) {
            groups.entry(d).or_default().push(f);
        }
    }
    groups
}

/// Whether every need holds for the group at `dir`, and the first value a need's key has now.
fn needs_hold(tree: &Tree<'_>, needs: &[Need], dir: &str) -> (bool, Option<String>) {
    let (mut held, mut value) = (true, None);
    for n in needs {
        let (holds, v) = need(tree, n, dir);
        value = value.or(v);
        held &= holds;
    }
    (held, value)
}

/// Whether a need of a pair holds for the group at `dir`; the value its key has now.
fn need(tree: &Tree<'_>, n: &Need, dir: &str) -> (bool, Option<String>) {
    match n {
        Need::Any(any) => (any.iter().any(|n| need(tree, n, dir).0), None),
        Need::Key { file, format, key } => {
            let file = path_of(&file.fill(|OfGroup::Dir| dir.into()));
            let value = |text: Option<String>| key_value(text.as_deref(), *format, key);
            let now = value(file.as_deref().and_then(|f| tree.now(f)));
            let was = value(file.as_deref().and_then(|f| tree.base(f)));
            (was.is_none() || now != was, now)
        }
        Need::File { set, added } => {
            let sel = Sel::of_group(tree, set, dir);
            let changed = |f: &String| sel.test(tree.now(f).as_deref()).is_some() && sel.differs(tree, f);
            let existing = tree.existing_anywhere();
            let mut asked = existing.iter().filter(|f| sel.has(tree, f) && (!added || tree.created(f)));
            (asked.any(changed), None)
        }
    }
}

/// The nearest directory, from the file's own up, holding `nearest` (`unless` a key of it says otherwise).
fn group_of(tree: &Tree<'_>, g: &Group, file: &str) -> Option<String> {
    let mut d = dir_of(file).to_owned();
    let found = loop {
        if join(&d, g.nearest.as_str()).is_some_and(|f| tree.exists(&f)) {
            break d;
        }
        if d.is_empty() {
            return None;
        }
        d = dir_of(&d).to_owned();
    };
    let left_out = g.unless.as_ref().is_some_and(|(format, test)| {
        let text = join(&found, g.nearest.as_str()).and_then(|f| tree.now(&f));
        text.and_then(|t| format.parse(&t).ok()).is_some_and(|doc| test.holds(&doc))
    });
    (!left_out).then_some(found)
}

/// The preconditions (`if`): each must hold in the project (`None` when one does not); the first one's group is
/// `{if}`.
fn condition(tree: &Tree<'_>, p: &Pair) -> Option<String> {
    let mut cond = String::new();
    let project = tree.project();
    for (i, s) in p.if_.iter().enumerate() {
        let sel = Sel::new(tree, s);
        let held = project.iter().filter(|f| sel.has(tree, f)).find_map(|f| sel.test(tree.now(f).as_deref()))?;
        if i == 0 {
            cond = held.unwrap_or_default();
        }
    }
    Some(cond)
}

/// The findings for the groups missing a need, as `says` reports: one per file, per group, or one in all.
fn report(tree: &Tree<'_>, says: &PairSays, missing: &[Missing], cond: &str) -> Vec<Said> {
    let shown = |d: &str| Some(tree.repo(d)).filter(|d| !d.is_empty()).unwrap_or_else(|| ".".to_owned());
    let said = |at: Option<&String>, message: String| Said { at: at.cloned(), line: None, message };
    match says {
        PairSays::File(says) => {
            let message = |f: &String| {
                tree.say(says, |hole| match hole {
                    PairFile::File => tree.repo(f).into(),
                    PairFile::If => cond.into(),
                })
            };
            missing.iter().flat_map(|(_, files, _)| files).map(|f| said(Some(f), message(f))).collect()
        }
        PairSays::Group(says) => {
            let message = |(dir, _, value): &Missing| {
                tree.say(says, |hole| match hole {
                    PairGroup::Dir => shown(dir).into(),
                    PairGroup::Value => value.clone().unwrap_or_else(|| "unset".to_owned()).into(),
                    PairGroup::If => cond.into(),
                })
            };
            missing.iter().map(|m| said(None, message(m))).collect()
        }
        PairSays::Once(says) => {
            let files: Vec<String> = missing.iter().flat_map(|(_, f, _)| f.iter().map(|x| tree.repo(x))).collect();
            let groups: Vec<String> = missing.iter().map(|(d, _, _)| shown(d)).collect();
            let message = tree.say(says, |hole| match hole {
                PairOnce::Files => few(&files).into(),
                PairOnce::Groups => groups.join(", ").into(),
                PairOnce::If => cond.into(),
            });
            vec![said(None, message)]
        }
    }
}

/// Each file of `changed` and its companion (04.59).
pub(super) fn companion(tree: &Tree<'_>, c: &Companion) -> Vec<Said> {
    let sel = Sel::new(tree, &c.changed);
    // Every file of the set when a companion may have changed, else the changed ones.
    let every = tree.changed().iter().any(|f| matches(tree, &c.places, f));
    let files: Vec<String> = if every {
        tree.project().into_iter().filter(|f| sel.has(tree, f) && tree.exists(f)).collect()
    } else {
        tree.existing().into_iter().filter(|f| sel.has(tree, f)).collect()
    };
    let mut out = Vec::new();
    for f in files {
        let path = |hole: &CompanionPath| match hole {
            CompanionPath::File => f.as_str().into(),
            CompanionPath::Dir => dir_of(&f).into(),
        };
        let cands: Vec<String> = c.first.iter().filter_map(|t| path_of(&t.fill(path))).collect();
        let chosen = cands.iter().position(|x| tree.exists(x));
        // The change touched the pair: the file, its companion, or one that came before it.
        let upto = chosen.map_or(cands.len(), |i| i + 1);
        if !tree.is_changed(&f) && !cands[..upto].iter().any(|x| tree.is_changed(x)) {
            continue;
        }
        let message = match chosen {
            None => tree.say(&c.says, |NoCompanion::File| tree.repo(&f).into()),
            Some(i) if tree.now(&cands[i]).unwrap_or_default().lines().any(|l| c.line.is_match(l)) => continue,
            Some(i) => tree.say(&c.unmatched, |hole| match hole {
                Unmatched::File => tree.repo(&f).into(),
                Unmatched::Companion => tree.repo(&cands[i]).into(),
            }),
        };
        out.push(Said { at: Some(f), line: None, message });
    }
    out
}

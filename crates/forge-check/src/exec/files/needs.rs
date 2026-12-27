//! `pair` with `needs` (04.58, 04.60): a changed file of a set comes with the files its needs name.

use std::collections::BTreeMap;

use forge_core::keypath::text;
use forge_packs::model::file_set::{FileSet, OfGroup};
use forge_packs::model::files::{Need, Needs, PairFile, PairGroup, PairOnce, PairSays};

use super::beside::path_of;
use super::sets::Set;
use super::{Said, Tree};

/// A group missing a need: its directory, its changed files, the value a need's key has now.
type Missing = (String, Vec<String>, Option<String>);

/// The changed files of `set` whose needs did not change with them (04.58–04.60).
pub(super) fn needs(tree: &Tree<'_>, set: &FileSet, n: &Needs) -> Vec<Said> {
    let of = Set::new(tree, set);
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in of.select(tree.changed().to_vec()) {
        // the directory holding the nearest file, else the whole change
        groups.entry(of.nearest(&f).unwrap_or_default()).or_default().push(f);
    }
    if groups.is_empty() || unheld_role(tree, &n.needs) {
        return Vec::new();
    }
    let mut missing: Vec<Missing> = Vec::new();
    for (dir, files) in groups {
        let (held, value) = needs_hold(tree, &n.needs, &dir);
        if !held {
            missing.push((dir, files, value));
        }
    }
    if missing.is_empty() {
        return Vec::new();
    }
    condition(tree, &n.if_).map(|cond| report(tree, &n.says, &missing, &cond)).unwrap_or_default()
}

/// Whether a need is a set whose roles hold no files here: nothing is then asserted (04.58).
fn unheld_role(tree: &Tree<'_>, needs: &[Need]) -> bool {
    needs.iter().any(|n| matches!(n, Need::File(set) if !Set::new(tree, &set.at("")).holds_any()))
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

/// Whether a need holds for the group at `dir`; the value its key has now.
fn need(tree: &Tree<'_>, n: &Need, dir: &str) -> (bool, Option<String>) {
    match n {
        Need::Any(any) => (any.iter().any(|n| need(tree, n, dir).0), None),
        Need::Key(at) => {
            let file = path_of(&at.file.fill(|OfGroup::Dir| dir.into()));
            let value = |read: Option<String>| {
                let doc = at.format.parse(&read?).ok()?;
                at.value(&doc).filter(|v| !v.is_null()).map(|v| text(&v))
            };
            let now = value(file.as_deref().and_then(|f| tree.now(f)));
            let was = value(file.as_deref().and_then(|f| tree.base(f)));
            (was.is_none() || now != was, now)
        }
        Need::File(set) => {
            let set = set.at(dir);
            (Set::new(tree, &set).select(tree.existing_anywhere()).next().is_some(), None)
        }
    }
}

/// The preconditions (`if`): each must hold in the project (`None` when one does not); the first one's group is
/// `{if}`.
fn condition(tree: &Tree<'_>, sets: &[FileSet]) -> Option<String> {
    let mut cond = String::new();
    let project = tree.project();
    for (i, set) in sets.iter().enumerate() {
        let set = Set::new(tree, set);
        let first = set.select(project.iter().cloned()).next()?;
        if i == 0 {
            cond = set.held(&first).flatten().unwrap_or_default();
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

/// A list for the agent, in the form 04.60 gives it: three items, then how many more, on one line.
fn few(items: &[String]) -> String {
    let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        s.push_str(&format!(" and {} more", items.len() - 3));
    }
    s
}

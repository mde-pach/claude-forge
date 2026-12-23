//! `pair` (04.58–04.60): a changed file of a set comes with the files its needs name, or its companion.

use std::collections::BTreeMap;

use forge_core::template::fill;
use forge_packs::model::files::{Companion, FileSet, Group, Pair, Report, Selection};

use forge_packs::model::values::{FilePattern, FilePatterns};

use super::sets::{Globs, Sel, dir_of, few, join, key_value, path_of};
use super::{Said, Tree};

/// A group missing a need: its directory, its changed files, the value a need's key has now.
type Missing = (String, Vec<String>, Option<String>);

/// A pair (04.58–04.60).
pub(super) fn pair(tree: &Tree<'_>, p: &Pair, says: &str) -> Result<Vec<Said>, String> {
    let every = FileSet::default();
    let side = p.changed.as_ref().unwrap_or(&every);
    if let Some(c) = &p.companion {
        return companion(tree, &side.set, c, says);
    }
    let sel = Sel::new(tree, &side.set, None)?;
    let judged = |f: &&String| {
        let text = tree.now(f).or_else(|| tree.base(f));
        sel.test(text.as_deref()).is_some() && sel.differs(tree, f)
    };
    let changed: Vec<String> = tree
        .changed()
        .iter()
        .filter(|f| sel.has(tree, f) && (side.deleted.is_some() || tree.exists(f)))
        .filter(judged)
        .cloned()
        .collect();
    let needs = p.needs.as_deref().unwrap_or_default();
    if changed.is_empty() || unheld_role(tree, needs)? {
        return Ok(Vec::new());
    }
    let mut missing: Vec<Missing> = Vec::new();
    for (dir, files) in groups(tree, p.group.as_ref(), changed) {
        let (held, value) = needs_hold(tree, needs, p.group.as_ref().map(|_| dir.as_str()))?;
        if !held {
            missing.push((dir, files, value));
        }
    }
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    Ok(condition(tree, p)?.map(|cond| report(tree, p, says, &missing, &cond)).unwrap_or_default())
}

/// Whether a need is a set whose roles hold no files here: the pair then asserts nothing (04.58).
fn unheld_role(tree: &Tree<'_>, needs: &[FileSet]) -> Result<bool, String> {
    for n in needs.iter().filter(|n| n.any.is_none() && n.key.is_none()) {
        if !Sel::new(tree, &n.set, Some(""))?.holds_any(tree) {
            return Ok(true);
        }
    }
    Ok(false)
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

/// Whether every need holds for a group (`dir`: its directory), and the first value a need's key has now.
fn needs_hold(tree: &Tree<'_>, needs: &[FileSet], dir: Option<&str>) -> Result<(bool, Option<String>), String> {
    let (mut held, mut value) = (true, None);
    for n in needs {
        let (holds, v) = need(tree, n, dir)?;
        value = value.or(v);
        held &= holds;
    }
    Ok((held, value))
}

/// Whether a need of a pair holds for a group (`dir`: its directory); the value its key has now.
fn need(tree: &Tree<'_>, n: &FileSet, dir: Option<&str>) -> Result<(bool, Option<String>), String> {
    if let Some(any) = &n.any {
        for a in any {
            if need(tree, a, dir)?.0 {
                return Ok((true, None));
            }
        }
        return Ok((false, None));
    }
    if let Some(key) = &n.key {
        let first = n.set.files.as_ref().and_then(|f| f.entries().first()).map(FilePattern::written);
        let file = path_of(&first.unwrap_or_default(), &[("dir", dir.unwrap_or_default())])
            .ok_or("a key's file names no repository path")?;
        let now = key_value(tree.now(&file).as_deref(), &file, key);
        let Some(was) = key_value(tree.base(&file).as_deref(), &file, key) else {
            return Ok((true, now));
        };
        return Ok((now.as_deref() != Some(was.as_str()), now));
    }
    let sel = Sel::new(tree, &n.set, dir)?;
    let existing = tree.existing_anywhere();
    let added = |f: &&String| n.added.is_none() || tree.created(f);
    let changed = |f: &String| sel.test(tree.now(f).as_deref()).is_some() && sel.differs(tree, f);
    Ok((existing.iter().filter(|f| sel.has(tree, f)).filter(added).any(changed), None))
}

/// The nearest directory, from the file's own up, holding `nearest` (`unless` its text matches).
fn group_of(tree: &Tree<'_>, g: &Group, file: &str) -> Option<String> {
    let mut d = dir_of(file).to_owned();
    let found = loop {
        if join(&d, &g.nearest).is_some_and(|f| tree.exists(&f)) {
            break d;
        }
        if d.is_empty() {
            return None;
        }
        d = dir_of(&d).to_owned();
    };
    if let Some(u) = &g.unless
        && join(&found, &g.nearest).and_then(|f| tree.now(&f)).is_some_and(|t| u.is_match(&t))
    {
        return None;
    }
    Some(found)
}

/// The preconditions (`if`): each must hold in the project (`None` when one does not); the first one's group is
/// `{if}`.
fn condition(tree: &Tree<'_>, p: &Pair) -> Result<Option<String>, String> {
    let mut cond = String::new();
    let project = tree.project();
    for (i, s) in p.if_.iter().flatten().enumerate() {
        let sel = Sel::new(tree, &s.set, None)?;
        match project.iter().filter(|f| sel.has(tree, f)).find_map(|f| sel.test(tree.now(f).as_deref())) {
            None => return Ok(None),
            Some(c) if i == 0 => cond = c.unwrap_or_default(),
            Some(_) => {}
        }
    }
    Ok(Some(cond))
}

/// The findings for the groups missing a need, as `report` says: one per file, per group, or one in all.
fn report(tree: &Tree<'_>, p: &Pair, says: &str, missing: &[Missing], cond: &str) -> Vec<Said> {
    let shown = |d: &str| if d.is_empty() { ".".to_owned() } else { d.to_owned() };
    let said = |at: Option<&String>, message: String| Said { at: at.cloned(), line: None, message };
    match (p.report.unwrap_or_default(), p.group.is_some()) {
        (Report::Each, false) => {
            let files = missing.iter().flat_map(|(_, files, _)| files);
            files.map(|f| said(Some(f), fill(says, &[("file", f), ("if", cond)]))).collect()
        }
        (Report::Each, true) => missing
            .iter()
            .map(|(dir, _, value)| {
                let value = value.as_deref().unwrap_or("unset");
                said(None, fill(says, &[("dir", &shown(dir)), ("value", value), ("if", cond)]))
            })
            .collect(),
        (Report::Once, _) => {
            let files: Vec<String> = missing.iter().flat_map(|(_, f, _)| f.iter().map(|x| tree.repo(x))).collect();
            let groups: Vec<String> = missing.iter().map(|(d, _, _)| shown(d)).collect();
            vec![said(None, fill(says, &[("files", &few(&files)), ("groups", &groups.join(", ")), ("if", cond)]))]
        }
    }
}

/// A template as a glob: `{file}` and `{dir}` any path.
fn template_glob(t: &str) -> String {
    t.replace("{file}", "**/*").replace("{dir}/", "**/").replace("{dir}", "**")
}

/// A pair of each file of `changed` and its companion (04.59).
fn companion(tree: &Tree<'_>, side: &Selection, c: &Companion, says: &str) -> Result<Vec<Said>, String> {
    let sel = Sel::new(tree, side, None)?;
    let globs = Globs::new(&FilePatterns::parse(&c.first.iter().map(|t| template_glob(t)).collect::<Vec<_>>())?, None)?;
    // Every file of the set when a companion may have changed, else the changed ones.
    let every = tree.changed().iter().any(|f| globs.has(tree, f));
    let files: Vec<String> = if every {
        tree.project().into_iter().filter(|f| sel.has(tree, f) && tree.exists(f)).collect()
    } else {
        tree.existing().into_iter().filter(|f| sel.has(tree, f)).collect()
    };
    let mut out = Vec::new();
    for f in files {
        let cands: Vec<String> =
            c.first.iter().filter_map(|t| path_of(t, &[("file", &f), ("dir", dir_of(&f))])).collect();
        let chosen = cands.iter().position(|x| tree.exists(x));
        // The change touched the pair: the file, its companion, or one that came before it.
        let upto = chosen.map_or(cands.len(), |i| i + 1);
        if !tree.is_changed(&f) && !cands[..upto].iter().any(|x| tree.is_changed(x)) {
            continue;
        }
        let message = match chosen {
            None => fill(says, &[("file", &f)]),
            Some(i) if tree.now(&cands[i]).unwrap_or_default().lines().any(|l| c.line.is_match(l)) => continue,
            Some(i) => fill(&c.unmatched, &[("file", &f), ("companion", &tree.repo(&cands[i]))]),
        };
        out.push(Said { at: Some(f), line: None, message });
    }
    Ok(out)
}

//! `pair` (04.58–04.60), `immutable` (04.61) and `forbidden` (04.62).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::sets::{Globs, Sel, SetW, dir_of, few, fill, join, key_value, name_of, regex};
use super::{Said, Tree};

/// A set of a pair as written: the file set fields, `added`, `deleted`, `key`, `any`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct PairSetW {
    #[serde(flatten)]
    set: SetW,
    #[serde(default)]
    added: bool,
    #[serde(default)]
    deleted: bool,
    key: Option<String>,
    #[serde(default)]
    any: Vec<PairSetW>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct GroupW {
    nearest: String,
    unless: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CompanionW {
    first: Vec<String>,
    line: String,
    unmatched: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Report {
    #[default]
    Each,
    Once,
}

/// `pair` as written.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct PairW {
    changed: Option<PairSetW>,
    group: Option<GroupW>,
    #[serde(default)]
    needs: Vec<PairSetW>,
    companion: Option<CompanionW>,
    #[serde(rename = "if", default)]
    if_: Vec<PairSetW>,
    #[serde(default)]
    report: Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ChangeKind {
    Modified,
    Deleted,
}

/// `immutable` as written.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct ImmutableW {
    #[serde(flatten)]
    set: SetW,
    changes: Option<Vec<ChangeKind>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct CopyOfW {
    pattern: String,
    original: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct SiblingW {
    name: String,
    #[serde(default)]
    ignored: bool,
}

/// `forbidden` as written.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct ForbiddenW {
    #[serde(flatten)]
    set: SetW,
    attribute: Option<String>,
    unless_attribute: Option<String>,
    #[serde(default)]
    added_only: bool,
    size_over: Option<u64>,
    copy_of: Option<CopyOfW>,
    #[serde(default)]
    marker: Vec<String>,
    #[serde(default)]
    directories: bool,
    sibling: Option<SiblingW>,
    #[serde(default)]
    depends_on: Vec<String>,
}

/// Whether a need of a pair holds for a group (`dir`: its directory); the value its key has now.
fn need(tree: &Tree<'_>, n: &PairSetW, dir: Option<&str>) -> Result<(bool, Option<String>), String> {
    if !n.any.is_empty() {
        for a in &n.any {
            if need(tree, a, dir)?.0 {
                return Ok((true, None));
            }
        }
        return Ok((false, None));
    }
    if let Some(key) = &n.key {
        let first = n.set.files.as_ref().and_then(|f| f.first()).cloned().unwrap_or_default();
        let file = join("", &fill(&first, &[("dir", dir.unwrap_or_default())]));
        let now = key_value(tree.now(&file).as_deref(), &file, key);
        let Some(was) = key_value(tree.base(&file).as_deref(), &file, key) else {
            return Ok((true, now));
        };
        return Ok((now.as_deref() != Some(was.as_str()), now));
    }
    let sel = Sel::new(tree, &n.set, dir)?;
    let ok = tree.existing().iter().any(|f| {
        sel.has(tree, f)
            && (!n.added || tree.created(f))
            && sel.test(tree.now(f).as_deref()).is_some()
            && sel.differs(tree, f)
    });
    Ok((ok, None))
}

/// The nearest directory, from the file's own up, holding `nearest` (`unless` its text matches).
fn group_of(tree: &Tree<'_>, g: &GroupW, unless: Option<&fancy_regex::Regex>, file: &str) -> Option<String> {
    let mut d = dir_of(file).to_owned();
    let found = loop {
        if tree.exists(&join(&d, &g.nearest)) {
            break d;
        }
        if d.is_empty() {
            return None;
        }
        d = dir_of(&d).to_owned();
    };
    if let Some(u) = unless
        && tree.now(&join(&found, &g.nearest)).is_some_and(|t| u.is_match(&t).unwrap_or(false))
    {
        return None;
    }
    Some(found)
}

/// A pair (04.58–04.60).
pub(super) fn pair(tree: &Tree<'_>, p: &PairW, common: &SetW, says: &str) -> Result<Vec<Said>, String> {
    if p.companion.is_some() {
        return companion(tree, p, common, says);
    }
    let side = p.changed.clone().unwrap_or_default();
    let side_set = side.set.or(common);
    let sel = Sel::new(tree, &side_set, None)?;
    let changed: Vec<String> = tree
        .changed()
        .iter()
        .filter(|f| sel.has(tree, f) && (side.deleted || tree.exists(f)))
        .filter(|f| {
            let text = tree.now(f).or_else(|| tree.base(f));
            sel.test(text.as_deref()).is_some() && sel.differs(tree, f)
        })
        .cloned()
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    // The groups: each directory holding `nearest`, or the whole change.
    let mut units: BTreeMap<String, Vec<String>> = BTreeMap::new();
    match &p.group {
        None => {
            units.insert(String::new(), changed);
        }
        Some(g) => {
            let unless = g.unless.as_deref().map(regex).transpose()?;
            for f in changed {
                if let Some(d) = group_of(tree, g, unless.as_ref(), &f) {
                    units.entry(d).or_default().push(f);
                }
            }
        }
    }
    // A need whose roles hold no files here makes the pair assert nothing (04.58).
    for n in &p.needs {
        if n.any.is_empty() && n.key.is_none() && !Sel::new(tree, &n.set, Some(""))?.holds_any() {
            return Ok(Vec::new());
        }
    }
    let mut missing: Vec<(String, Vec<String>, Option<String>)> = Vec::new();
    for (dir, files) in units {
        let d = p.group.as_ref().map(|_| dir.as_str());
        let mut value = None;
        let mut ok = true;
        for n in &p.needs {
            let (holds, v) = need(tree, n, d)?;
            value = value.or(v);
            ok &= holds;
        }
        if !ok {
            missing.push((dir, files, value));
        }
    }
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    // The preconditions (`if`): each must hold in the project; the first one's group is `{if}`.
    let mut cond = String::new();
    let project = tree.project();
    for (i, s) in p.if_.iter().enumerate() {
        let sel = Sel::new(tree, &s.set, None)?;
        let hit = project.iter().filter(|f| sel.has(tree, f)).find_map(|f| sel.test(tree.now(f).as_deref()));
        match hit {
            None => return Ok(Vec::new()),
            Some(c) if i == 0 => cond = c.unwrap_or_default(),
            Some(_) => {}
        }
    }
    let shown = |d: &str| {
        if d.is_empty() { ".".to_owned() } else { d.to_owned() }
    };
    let mut out = Vec::new();
    match (p.report, p.group.is_some()) {
        (Report::Each, false) => {
            for (_, files, _) in &missing {
                for f in files {
                    let message = fill(says, &[("file", f), ("if", &cond)]);
                    out.push(Said { at: Some(f.clone()), line: None, message });
                }
            }
        }
        (Report::Each, true) => {
            for (dir, _, value) in &missing {
                let message =
                    fill(says, &[("dir", &shown(dir)), ("value", value.as_deref().unwrap_or("unset")), ("if", &cond)]);
                out.push(Said { at: None, line: None, message });
            }
        }
        (Report::Once, _) => {
            let files: Vec<String> = missing.iter().flat_map(|(_, f, _)| f.iter().map(|x| tree.repo(x))).collect();
            let groups: Vec<String> = missing.iter().map(|(d, _, _)| shown(d)).collect();
            let message = fill(says, &[("files", &few(&files)), ("groups", &groups.join(", ")), ("if", &cond)]);
            out.push(Said { at: None, line: None, message });
        }
    }
    Ok(out)
}

/// A template as a glob: `{file}` and `{dir}` any path.
fn template_glob(t: &str) -> String {
    t.replace("{file}", "**/*").replace("{dir}/", "**/").replace("{dir}", "**")
}

/// A pair of each file of `changed` and its companion (04.59).
fn companion(tree: &Tree<'_>, p: &PairW, common: &SetW, says: &str) -> Result<Vec<Said>, String> {
    let Some(c) = &p.companion else {
        return Ok(Vec::new());
    };
    let side = p.changed.clone().unwrap_or_default();
    let sel = Sel::new(tree, &side.set.or(common), None)?;
    let globs = Globs::new(tree, &c.first.iter().map(|t| template_glob(t)).collect::<Vec<_>>())?;
    let line = regex(&c.line)?;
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
            c.first.iter().map(|t| join("", &fill(t, &[("file", &f), ("dir", dir_of(&f))]))).collect();
        let chosen = cands.iter().position(|x| tree.exists(x));
        // The change touched the pair: the file, its companion, or one that came before it.
        let upto = chosen.map_or(cands.len(), |i| i + 1);
        if !tree.is_changed(&f) && !cands[..upto].iter().any(|x| tree.is_changed(x)) {
            continue;
        }
        let message = match chosen {
            None => fill(says, &[("file", &f)]),
            Some(i) => {
                let text = tree.now(&cands[i]).unwrap_or_default();
                if text.lines().any(|l| line.is_match(l).unwrap_or(false)) {
                    continue;
                }
                fill(&c.unmatched, &[("file", &f), ("companion", &tree.repo(&cands[i]))])
            }
        };
        out.push(Said { at: Some(f), line: None, message });
    }
    Ok(out)
}

/// Files the base had that the change modified or deleted (04.61).
pub(super) fn immutable(tree: &Tree<'_>, m: &ImmutableW, common: &SetW, says: &str) -> Result<Vec<Said>, String> {
    let sel = Sel::new(tree, &m.set.or(common), None)?;
    let allowed = |k: ChangeKind| m.changes.as_ref().is_none_or(|c| c.contains(&k));
    let mut out = Vec::new();
    for f in tree.changed() {
        if !sel.has(tree, f) || !tree.in_base(f) {
            continue;
        }
        let Some(was) = tree.base(f) else { continue };
        if sel.test(Some(&was)).is_none() {
            continue;
        }
        let what = match tree.now(f) {
            None => ChangeKind::Deleted,
            Some(now) => {
                let same = match &sel.compare {
                    Some(l) => l.read(f, Some(&was)) == l.read(f, Some(&now)),
                    None => was == now,
                };
                if same {
                    continue;
                }
                ChangeKind::Modified
            }
        };
        if !allowed(what) {
            continue;
        }
        let what = match what {
            ChangeKind::Modified => "modified",
            ChangeKind::Deleted => "deleted",
        };
        out.push(Said { at: Some(f.clone()), line: None, message: fill(says, &[("file", f), ("what", what)]) });
    }
    Ok(out)
}

/// An attribute test: `name` (set) or `name=value`.
fn attribute_holds(spec: &str, value: Option<&String>) -> bool {
    match (spec.split_once('='), value) {
        (_, None) => false,
        (Some((_, want)), Some(v)) => v == want,
        (None, Some(v)) => v != "false",
    }
}

/// The ancestors of a path, shallowest first (`a`, `a/b` for `a/b/c`).
fn ancestors(f: &str) -> Vec<String> {
    let parts: Vec<&str> = f.split('/').collect();
    (1..parts.len()).map(|n| parts[..n].join("/")).collect()
}

/// Files that do not belong in the change (04.62): each finding with the file it judged (its attribution), a path
/// placed once, a finding under a directory that has one being that directory's (04.66).
pub(super) fn forbidden(
    tree: &Tree<'_>,
    t: &ForbiddenW,
    common: &SetW,
    says: &str,
) -> Result<Vec<(Said, String)>, String> {
    let set = t.set.or(common);
    let sel = Sel::new(tree, &set, None)?;
    let has = |p: &str| sel.has(tree, p);
    let project = tree.project();
    // The set's files: changed ones (every project file in the full report); without `files`, the rule's files.
    let mut domain: BTreeSet<String> = match (set.files.is_some(), tree.whole()) {
        (false, _) => tree.scope().filter(|p| tree.exists(p)).cloned().collect(),
        (true, true) => project.iter().cloned().collect(),
        (true, false) => tree.existing().into_iter().collect(),
    };
    // R206: a file asked because a `depends_on` file changed is the change's finding (attributed to that file).
    let mut asked_by: BTreeMap<String, String> = BTreeMap::new();
    if !tree.whole() && !t.depends_on.is_empty() {
        // A changed file of `depends_on` holds for its own directory and below: the set's files there are asked.
        let deps = Globs::new(tree, &t.depends_on)?;
        let dirs: Vec<(String, &String)> = tree
            .changed()
            .iter()
            .filter(|f| deps.has(tree, f))
            .map(|f| (if dir_of(f).is_empty() { String::new() } else { format!("{}/", dir_of(f)) }, f))
            .collect();
        for f in project.iter().filter(|f| has(f)) {
            if domain.contains(f) {
                continue;
            }
            if let Some((_, dep)) = dirs.iter().find(|(d, _)| f.starts_with(d.as_str())) {
                asked_by.insert(f.clone(), (*dep).clone());
                domain.insert(f.clone());
            }
        }
    }
    let copy = t.copy_of.as_ref().map(|c| regex(&c.pattern).map(|r| (r, c.original.clone()))).transpose()?;
    let candidates: Vec<String> = domain
        .into_iter()
        .filter(|f| has(f) && tree.exists(f))
        .filter(|f| sel.test(tree.now(f).as_deref()).is_some())
        .filter(|f| !t.added_only || tree.created(f))
        .collect();
    let attribute = t.attribute.as_deref().map(|a| (a, tree.attribute(a.split('=').next().unwrap_or(a), &candidates)));
    let unless =
        t.unless_attribute.as_deref().map(|a| (a, tree.attribute(a.split('=').next().unwrap_or(a), &candidates)));
    let size = |f: &str| std::fs::metadata(tree.exec.root.join(tree.repo(f))).ok().map(|m| m.len());
    let base_size = |f: &str| tree.base(f).map(|t| t.len() as u64);
    let mut placed: Vec<(String, Said, String)> = Vec::new();
    for f in candidates {
        if let Some((spec, set)) = &attribute
            && !attribute_holds(spec, set.get(&f))
        {
            continue;
        }
        if let Some((spec, set)) = &unless
            && attribute_holds(spec, set.get(&f))
        {
            continue;
        }
        if let Some(limit) = t.size_over {
            let over = |s: Option<u64>| s.is_some_and(|s| s > limit);
            // A file over it, or taken past it by the change.
            if !over(size(&f)) || (!tree.whole() && tree.is_changed(&f) && tree.in_base(&f) && over(base_size(&f))) {
                continue;
            }
        }
        let mut vars: Vec<(&str, String)> = vec![("file", tree.repo(&f))];
        if let Some((re, original)) = &copy {
            let name = name_of(&f);
            if !re.is_match(name).unwrap_or(false) {
                continue;
            }
            let orig = join(dir_of(&f), &re.replace(name, original.as_str()));
            if orig == f || !tree.exists(&orig) {
                continue;
            }
            vars.push(("original", tree.repo(&orig)));
        }
        let at = if t.directories {
            // The shallowest directory every file of which is in the set.
            let dir = ancestors(&f).into_iter().find(|d| {
                let prefix = format!("{d}/");
                project.iter().filter(|p| p.starts_with(&prefix)).all(|p| has(p))
            });
            match dir {
                Some(d) => format!("{d}/"),
                None => f.clone(),
            }
        } else if !t.marker.is_empty() {
            let dir = ancestors(&f).into_iter().find(|d| t.marker.iter().any(|m| tree.exists(&join(d, m))));
            match dir {
                Some(d) => format!("{d}/"),
                None => continue,
            }
        } else if let Some(s) = &t.sibling {
            let sib = join(dir_of(&f), &s.name);
            if tree.ignored(&sib) != s.ignored {
                continue;
            }
            sib
        } else {
            f.clone()
        };
        if placed.iter().any(|(p, _, _)| *p == at) {
            continue;
        }
        let refs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let message = fill(says, &refs);
        let judged = asked_by.remove(&f).unwrap_or(f);
        placed.push((at.clone(), Said { at: Some(at), line: None, message }, judged));
    }
    let dirs: Vec<String> = placed.iter().filter(|(p, _, _)| p.ends_with('/')).map(|(p, _, _)| p.clone()).collect();
    Ok(placed
        .into_iter()
        .filter(|(at, _, _)| !dirs.iter().any(|d| d != at && at.starts_with(d.as_str())))
        .map(|(_, said, judged)| (said, judged))
        .collect())
}

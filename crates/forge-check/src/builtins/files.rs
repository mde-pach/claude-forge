//! `forge_files`: the running rule's file targets (§6.2 `pair`, `immutable`, `forbidden`,
//! `related`) on the change. Pairs, immutable files and related files compare the change with
//! its base, so their findings are the change's as they are (§10.4); forbidden files are
//! attributed by the checker, as findings in the files they name. The check they run as is [`forge_packs::files::check_of`].

use super::blocks::{Block, End, count};
use forge_core::template::fill_with;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::sync::OnceLock;

use forge_core::builtin::Scope;
use forge_core::{Finding, NoteKind, Report};
use forge_packs::files::{
    Compare, ContentTest, FileSet, ForbiddenTarget, ImmutableTarget, PairReport, PairTarget,
    RelatedTarget,
};
use forge_packs::model::Target;
use regex::Regex;

use super::{Invocation, Registry, finish};
use crate::scope::{Excluded, GlobList};

pub(super) fn register(r: &mut Registry) {
    r.register_raw("files", files);
}

/// The repository as the running check sees it.
struct World<'a> {
    inv: &'a Invocation<'a>,
    changed: HashSet<&'a str>,
    project: OnceLock<Vec<String>>,
}

/// The directory of a path ("" at the root).
fn dir_of(p: &str) -> &str {
    p.trim_end_matches('/')
        .rsplit_once('/')
        .map_or("", |(d, _)| d)
}

/// `a/b` from `a` and `b`, either possibly empty.
fn join(dir: &str, name: &str) -> String {
    let parts: Vec<&str> = dir
        .split('/')
        .chain(name.split('/'))
        .filter(|s| !s.is_empty())
        .collect();
    parts.join("/")
}

/// A template with `{file}` and `{dir}` filled, empty segments collapsed.
fn fill(t: &str, file: &str, dir: &str) -> String {
    join("", &fill_with(t, &[("file", file), ("dir", dir)]))
}

impl<'a> World<'a> {
    fn new(inv: &'a Invocation<'a>) -> World<'a> {
        World {
            inv,
            changed: inv.ctx.changed.iter().map(String::as_str).collect(),
            project: OnceLock::new(),
        }
    }

    fn all(&self) -> bool {
        self.inv.ctx.scope == Scope::All
    }

    fn is_changed(&self, p: &str) -> bool {
        self.changed.contains(p)
    }

    fn exists(&self, p: &str) -> bool {
        self.inv.root().join(p).is_file()
    }

    fn now(&self, p: &str) -> Option<String> {
        std::fs::read_to_string(self.inv.root().join(p)).ok()
    }

    /// The file as the base had it: a changed file's base copy, any other as it is.
    fn base(&self, p: &str) -> Option<String> {
        if self.is_changed(p) {
            self.inv
                .base_copy(p)
                .and_then(|b| std::fs::read_to_string(b).ok())
        } else {
            self.now(p)
        }
    }

    /// A changed file the base did not have.
    fn created(&self, p: &str) -> bool {
        self.is_changed(p) && self.inv.base_copy(p).is_none() && self.exists(p)
    }

    /// The changed files that exist now.
    fn existing(&self) -> impl Iterator<Item = &String> {
        self.inv.ctx.changed.iter().filter(|p| self.exists(p))
    }

    /// The project's files: tracked, and untracked but not ignored; Forge's exclusions aside.
    fn project(&self) -> &[String] {
        self.project.get_or_init(|| {
            let git = crate::change::Git::new(self.inv.root());
            let out = git
                .run(&["ls-files", "-z", "-co", "--exclude-standard"])
                .unwrap_or_default();
            let excluded = Excluded::of(&self.inv.roles);
            crate::change::split_z(&out)
                .filter(|f| !excluded.contains(f))
                .collect()
        })
    }

    /// The globs with their roles replaced by their patterns.
    fn globs(&self, globs: &[String]) -> GlobList {
        GlobList::new(&self.inv.roles.expand(globs))
    }

    /// Whether git ignores the path.
    fn ignored(&self, p: &str) -> bool {
        crate::change::Git::new(self.inv.root())
            .run(&["check-ignore", "-q", "--no-index", "--", p])
            .is_ok()
    }

    /// The files of `paths` whose git attribute `attr` is set.
    fn attribute_set(&self, attr: &str, paths: &[&String]) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let git = crate::change::Git::new(self.inv.root());
        for chunk in paths.chunks(200) {
            let mut args = vec!["check-attr", "-z", attr, "--"];
            args.extend(chunk.iter().map(|p| p.as_str()));
            let Ok(bytes) = git.run(&args) else { continue };
            let fields: Vec<String> = crate::change::split_z(&bytes).collect();
            for f in fields.chunks(3) {
                if let [path, _, value] = f
                    && matches!(value.as_str(), "true" | "set")
                {
                    out.insert(path.clone());
                }
            }
        }
        out
    }
}

/// A set compiled: its globs, `matching`, its content test.
struct Sel {
    globs: Option<GlobList>,
    matching: Option<GlobList>,
    content: Option<(Regex, Option<u32>)>,
    compare: Option<Lines>,
}

fn content_of(c: &Option<ContentTest>) -> Option<(Regex, Option<u32>)> {
    // validated when the rule loaded
    c.as_ref()
        .and_then(|c| Regex::new(&c.pattern).ok().map(|r| (r, c.lines)))
}

impl Sel {
    /// `dir`: a group's directory for `{dir}`.
    fn of(w: &World<'_>, s: &FileSet, dir: Option<&str>) -> Sel {
        let files: Vec<String> = match dir {
            Some(d) => s.files.iter().map(|f| fill(f, "", d)).collect(),
            None => s.files.clone(),
        };
        Sel {
            globs: (!files.is_empty()).then(|| w.globs(&files)),
            matching: (!s.matching.is_empty()).then(|| GlobList::new(&s.matching)),
            content: content_of(&s.content),
            compare: s.compare.as_ref().map(|c| Lines::of(c, w.inv.root())),
        }
    }

    /// Whether its globs hold a pattern (a role with none holds nothing).
    fn holds_any(&self) -> bool {
        self.globs.as_ref().is_some_and(GlobList::has_include)
    }

    /// Whether the path is in the set's globs (a role with no pattern holds nothing).
    fn has(&self, p: &str) -> bool {
        self.globs
            .as_ref()
            .is_some_and(|g| g.has_include() && g.matches(p))
            && self.matching.as_ref().is_none_or(|m| m.matches(p))
    }
}

/// The content test on a text: whether it holds, and its first group.
fn test(c: &Option<(Regex, Option<u32>)>, text: Option<&str>) -> Option<Option<String>> {
    let Some((re, lines)) = c else {
        return Some(None);
    };
    let text = text?;
    let head;
    let t = match lines {
        Some(n) => {
            head = text
                .lines()
                .take(*n as usize)
                .collect::<Vec<_>>()
                .join("\n");
            head.as_str()
        }
        None => text,
    };
    let caps = re.captures(t)?;
    Some(caps.get(1).map(|m| m.as_str().to_owned()))
}

/// What counts as a change of a file (`compare`), compiled.
struct Lines {
    skip: Vec<Regex>,
    /// The languages' line comments, with `comments`.
    comments: Vec<forge_packs::files::CommentSyntax>,
    blocks: Vec<Block>,
    only: Option<Regex>,
    indent: bool,
}

impl Lines {
    fn of(c: &Compare, root: &std::path::Path) -> Lines {
        let re = |s: &str| Regex::new(s).ok();
        Lines {
            skip: c.skip.iter().filter_map(|s| re(s)).collect(),
            comments: if c.comments {
                forge_packs::files::comment_table(Some(root))
            } else {
                Vec::new()
            },
            blocks: c.blocks.iter().filter_map(Block::of).collect(),
            only: c.only.as_deref().and_then(re),
            indent: c.indent,
        }
    }

    /// The lines of `path` that count, in order.
    fn read(&self, path: &str, text: Option<&str>) -> Vec<String> {
        let comments = forge_packs::files::comment_prefixes(&self.comments, path);
        let comment = |l: &str| {
            let t = l.trim_start();
            comments.iter().any(|p| t.starts_with(p.as_str()))
        };
        let mut out = Vec::new();
        let mut open: Option<(&End, i64)> = None;
        for l in text.unwrap_or("").lines() {
            if let Some((end, depth)) = &mut open {
                match end {
                    End::Through(re) => {
                        if re.is_match(l) {
                            open = None;
                        }
                        continue;
                    }
                    End::Balance(o, c) => {
                        *depth += count(l, *o) - count(l, *c);
                        if *depth <= 0 {
                            open = None;
                        }
                        continue;
                    }
                    End::Until(re) => {
                        if !re.is_match(l) {
                            continue;
                        }
                        open = None;
                    }
                }
            }
            // a skipped line starts no block (`// relations(` is a comment)
            if l.trim().is_empty() || self.skip.iter().any(|r| r.is_match(l)) || comment(l) {
                continue;
            }
            if let Some(Block { end, .. }) = self.blocks.iter().find(|b| b.from.is_match(l)) {
                open = match end {
                    End::Through(re) if re.is_match(l) => None,
                    End::Balance(o, c) if count(l, *o) - count(l, *c) <= 0 => None,
                    End::Balance(o, c) => Some((end, count(l, *o) - count(l, *c))),
                    _ => Some((end, 0)),
                };
                continue;
            }
            out.push(if self.indent { l.trim() } else { l }.to_owned());
        }
        // `only`: what it matches in the lines kept, match by match, spaces as one
        match &self.only {
            Some(re) => {
                let text = out.join("\n");
                re.find_iter(&text)
                    .map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" "))
                    .collect()
            }
            None => out,
        }
    }
}

/// Whether a changed file's change counts: its texts differ as `compare` reads them.
fn differs(w: &World<'_>, lines: &Option<Lines>, p: &str) -> bool {
    match lines {
        Some(l) => l.read(p, w.base(p).as_deref()) != l.read(p, w.now(p).as_deref()),
        None => true,
    }
}

/// A list for the agent: three paths, then how many more.
fn few(items: &[String]) -> String {
    let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        s.push_str(&format!(" and {} more", items.len() - 3));
    }
    s
}

/// A text with each `{<data>[<fact>].<key>}` filled (§6.2): the builtin data `<data>`'s entry
/// named by the repository root's fact `<fact>` (§5.4), its `<key>`; the fact's value where the
/// entry has none (`{lock[js.pm].exec}`: `pnpm` where pnpm is the package manager).
fn fact_data(root: &std::path::Path, text: &str) -> String {
    static RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"\{([a-z_]+)\[([a-z0-9_.]+)\]\.([a-z_]+)\}").expect("regex")
    });
    if !RE.is_match(text) {
        return text.to_owned();
    }
    let facts = forge_detect::signals::facts_of(root, root, &[]);
    RE.replace_all(text, |c: &regex::Captures<'_>| {
        let value = facts.get(&c[2]).cloned().unwrap_or_default();
        forge_packs::builtin_data::of(&c[1], Some(root))
            .ok()
            .and_then(|d| d.get(&value)?.get(&c[3])?.as_str().map(str::to_owned))
            .unwrap_or(value)
    })
    .into_owned()
}

/// The value at a dotted key of a file, as text.
fn key_value(text: Option<&str>, path: &str, key: &str) -> Option<String> {
    let format = forge_helpers::keys::doc::format_of(path)?;
    let doc = forge_helpers::keys::doc::parse(format, text?).ok()?;
    let mut v = &doc;
    for k in key.split('.') {
        v = v.get(k)?;
    }
    (!v.is_null()).then(|| forge_helpers::keys::doc::show(Some(v)))
}

/// Whether the set of a pair's `needs` holds for a unit (`dir`: its group's); the value its
/// key now has.
fn need(w: &World<'_>, n: &FileSet, dir: Option<&str>) -> (bool, Option<String>) {
    if !n.any.is_empty() {
        let ok = n.any.iter().any(|a| need(w, a, dir).0);
        return (ok, None);
    }
    if let Some(key) = &n.key {
        let file = match dir {
            Some(d) => fill(&n.files[0], "", d),
            None => n.files[0].clone(),
        };
        let now = key_value(w.now(&file).as_deref(), &file, key);
        let Some(was) = key_value(w.base(&file).as_deref(), &file, key) else {
            return (true, now);
        };
        return (now.as_deref() != Some(was.as_str()), now);
    }
    let sel = Sel::of(w, n, dir);
    let ok = w.existing().any(|f| {
        sel.has(f)
            && (!n.added || w.created(f))
            && test(&sel.content, w.now(f).as_deref()).is_some()
            && differs(w, &sel.compare, f)
    });
    (ok, None)
}

/// A pair whose `changed` needs its `needs`.
fn pair(w: &World<'_>, p: &PairTarget, rule: &str) -> (Vec<Finding>, Option<String>) {
    let none = (Vec::new(), None);
    if w.all() {
        return none;
    }
    let side = p.changed.clone().unwrap_or_default();
    let sel = Sel::of(w, &side, None);
    let candidates: Vec<String> = if side.files.is_empty() {
        w.inv.files.clone()
    } else {
        w.inv
            .ctx
            .changed
            .iter()
            .filter(|f| sel.has(f) && (side.deleted || w.exists(f)))
            .cloned()
            .collect()
    };
    let changed: Vec<String> = candidates
        .into_iter()
        .filter(|f| {
            let text = w.now(f).or_else(|| w.base(f));
            test(&sel.content, text.as_deref()).is_some() && differs(w, &sel.compare, f)
        })
        .collect();
    if changed.is_empty() {
        return none;
    }
    // the units: each group (its directory, "" at the root), or the whole change
    let mut units: BTreeMap<String, Vec<String>> = BTreeMap::new();
    match &p.group {
        None => {
            units.insert(String::new(), changed);
        }
        Some(g) => {
            let unless = g.unless.as_deref().and_then(|u| Regex::new(u).ok());
            for f in changed {
                let mut d = dir_of(&f).to_owned();
                let found = loop {
                    if w.exists(&join(&d, &g.nearest)) {
                        break Some(d);
                    }
                    if d.is_empty() {
                        break None;
                    }
                    d = dir_of(&d).to_owned();
                };
                let Some(d) = found else { continue };
                if let Some(u) = &unless
                    && w.now(&join(&d, &g.nearest)).is_some_and(|t| u.is_match(&t))
                {
                    continue;
                }
                units.entry(d).or_default().push(f);
            }
        }
    }
    // a need whose roles hold no pattern here (no Changesets, no towncrier directory): the
    // pair asserts nothing
    let unset =
        |n: &FileSet| n.any.is_empty() && n.key.is_none() && !Sel::of(w, n, Some("")).holds_any();
    if p.needs.iter().any(unset) {
        return none;
    }
    let mut missing: Vec<(String, Vec<String>, Option<String>)> = Vec::new();
    for (dir, files) in units {
        let d = p.group.as_ref().map(|_| dir.as_str());
        let mut value = None;
        let mut ok = true;
        for n in &p.needs {
            let (holds, v) = need(w, n, d);
            value = value.or(v);
            ok &= holds;
        }
        if !ok {
            missing.push((dir, files, value));
        }
    }
    if missing.is_empty() {
        return none;
    }
    // the preconditions: asked only when something is missing
    let mut cond = String::new();
    for (i, s) in p.if_.iter().enumerate() {
        let sel = Sel::of(w, s, None);
        let hit = w
            .project()
            .iter()
            .filter(|f| sel.has(f))
            .find_map(|f| test(&sel.content, w.now(f).as_deref()));
        match hit {
            None => return none,
            Some(c) if i == 0 => cond = c.unwrap_or_default(),
            Some(_) => {}
        }
    }
    let shown = |d: &str| {
        if d.is_empty() {
            ".".to_owned()
        } else {
            d.to_owned()
        }
    };
    let mut out = Vec::new();
    match (p.report, p.group.is_some()) {
        (PairReport::Each, false) => {
            for (_, files, _) in &missing {
                for f in files {
                    let m = fill_with(&p.says, &[("file", f), ("if", &cond)]);
                    out.push(Finding::error(rule, m).at(f.as_str(), Some(0)));
                }
            }
        }
        (PairReport::Each, true) => {
            for (dir, _, value) in &missing {
                let m = fill_with(
                    &p.says,
                    &[
                        ("dir", &shown(dir)),
                        ("value", value.as_deref().unwrap_or("unset")),
                        ("if", &cond),
                    ],
                );
                out.push(Finding::error(rule, m));
            }
        }
        (PairReport::Once, _) => {
            let files: Vec<String> = missing.iter().flat_map(|(_, f, _)| f.clone()).collect();
            let groups: Vec<String> = missing.iter().map(|(d, _, _)| shown(d)).collect();
            let m = fill_with(
                &p.says,
                &[
                    ("files", &few(&files)),
                    ("groups", &groups.join(", ")),
                    ("if", &cond),
                ],
            );
            out.push(Finding::error(rule, m));
        }
    }
    let hint = p.hint.as_ref().map(|h| fill_with(h, &[("if", &cond)]));
    (out, hint)
}

/// A pair of each file of `changed` and its companion.
fn companion(w: &World<'_>, p: &PairTarget, rule: &str) -> Vec<Finding> {
    let Some(c) = &p.companion else {
        return Vec::new();
    };
    let side = p.changed.clone().unwrap_or_default();
    let sel = Sel::of(w, &side, None);
    let globs = GlobList::new(
        &c.first
            .iter()
            .map(|t| forge_packs::files::template_glob(t))
            .collect::<Vec<_>>(),
    );
    let line = Regex::new(&c.line).ok();
    // the files to ask: every one when a companion may have changed, else the changed ones
    let every = w.all() || w.inv.ctx.changed.iter().any(|f| globs.any(f));
    let files: Vec<String> = if every {
        w.project()
            .iter()
            .filter(|f| sel.has(f) && w.exists(f))
            .cloned()
            .collect()
    } else {
        w.existing().filter(|f| sel.has(f)).cloned().collect()
    };
    let mut out = Vec::new();
    for f in files {
        let cands: Vec<String> = c.first.iter().map(|t| fill(t, &f, dir_of(&f))).collect();
        let chosen = cands.iter().position(|x| w.exists(x));
        // the change touched the pair: the file, its companion, or one that came before it
        let upto = chosen.map_or(cands.len(), |i| i + 1);
        if !w.all() && !w.is_changed(&f) && !cands[..upto].iter().any(|x| w.is_changed(x)) {
            continue;
        }
        let m = match chosen {
            None => fill_with(&p.says, &[("file", &f)]),
            Some(i) => {
                let text = w.now(&cands[i]).unwrap_or_default();
                if line
                    .as_ref()
                    .is_some_and(|re| text.lines().any(|l| re.is_match(l)))
                {
                    continue;
                }
                fill_with(&c.unmatched, &[("file", &f), ("companion", &cands[i])])
            }
        };
        out.push(Finding::error(rule, m).at(f.as_str(), Some(0)));
    }
    out
}

/// Files of the base that the change modified or deleted.
fn immutable(w: &World<'_>, t: &ImmutableTarget, rule: &str) -> Vec<Finding> {
    if w.all() {
        return Vec::new();
    }
    let set = FileSet {
        files: t.files.clone(),
        matching: t.matching.clone(),
        ..FileSet::default()
    };
    let sel = Sel::of(w, &set, None);
    let content = content_of(&t.content);
    let lines = t.compare.as_ref().map(|c| Lines::of(c, w.inv.root()));
    let mut out = Vec::new();
    for f in &w.inv.ctx.changed {
        if !sel.has(f) {
            continue;
        }
        let Some(was) = w.base(f) else { continue };
        if w.inv.base_copy(f).is_none() || test(&content, Some(&was)).is_none() {
            continue;
        }
        let what = match w.now(f) {
            None if w.exists(f) => continue,
            None => "deleted",
            Some(now) => {
                let same = match &lines {
                    Some(l) => l.read(f, Some(&was)) == l.read(f, Some(&now)),
                    None => was == now,
                };
                if same {
                    continue;
                }
                "modified"
            }
        };
        let m = fill_with(&t.says, &[("file", f), ("what", what)]);
        out.push(Finding::error(rule, m).at(f.as_str(), Some(0)));
    }
    out
}

/// Files of the change that do not belong in it: where each finding goes, its text, and whether
/// it is the file's own (`<path>:0`, the whole file, which the checker attributes by its path;
/// one at a directory or at a sibling the change may not touch is text, as it is).
fn forbidden(w: &World<'_>, t: &ForbiddenTarget) -> Vec<(String, String, bool)> {
    let sel = (!t.files.is_empty()).then(|| w.globs(&t.files));
    let has = |p: &str| sel.as_ref().is_none_or(|g| g.has_include() && g.matches(p));
    let mut domain: Vec<String> = if t.files.is_empty() {
        w.inv.scope_files()
    } else if w.all() {
        w.project().to_vec()
    } else {
        let deps = (!t.depends_on.is_empty()).then(|| w.globs(&t.depends_on));
        let mut d: Vec<String> = w.existing().cloned().collect();
        // a changed file of `depends_on` holds for its own directory and below (a nested
        // .gitignore ignores nothing outside it): the set's project files there are asked
        let dirs: Vec<String> = deps
            .map(|g| {
                w.inv
                    .ctx
                    .changed
                    .iter()
                    .filter(|f| g.any(f))
                    .map(|f| {
                        f.rsplit_once('/')
                            .map_or(String::new(), |(d, _)| format!("{d}/"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !dirs.is_empty() {
            d.extend(
                w.project()
                    .iter()
                    .filter(|f| has(f) && dirs.iter().any(|d| f.starts_with(d.as_str())))
                    .cloned(),
            );
        }
        d
    };
    domain.sort();
    domain.dedup();
    let content = content_of(&t.content);
    let candidates: Vec<&String> = domain
        .iter()
        .filter(|f| (t.directories || has(f)) && w.exists(f))
        .filter(|f| test(&content, w.now(f).as_deref()).is_some())
        .collect();
    let attributed = t
        .attribute
        .as_deref()
        .map(|a| w.attribute_set(a, &candidates));
    let mut out = Vec::new();
    for f in candidates {
        if attributed.as_ref().is_some_and(|a| !a.contains(f.as_str())) {
            continue;
        }
        let ancestors = || {
            let parts: Vec<&str> = f.split('/').collect();
            (1..parts.len()).map(move |n| parts[..n].join("/"))
        };
        let at = if t.directories {
            match ancestors().find(|d| has(&format!("{d}/"))) {
                Some(d) => format!("{d}/"),
                None if has(f) => f.clone(),
                None => continue,
            }
        } else if !t.marker.is_empty() {
            let root = w.inv.root();
            match ancestors().find(|d| t.marker.iter().any(|m| root.join(d).join(m).is_file())) {
                Some(d) => format!("{d}/"),
                None => continue,
            }
        } else if let Some(s) = &t.sibling {
            let sib = join(dir_of(f), &s.name);
            if w.ignored(&sib) != s.ignored {
                continue;
            }
            sib
        } else {
            f.clone()
        };
        // a plain target's finding is the file's own; a placed one is text, as a directory's
        let own = !t.directories && t.marker.is_empty() && t.sibling.is_none();
        out.push((at, fill_with(&t.says, &[("file", f)]), own));
    }
    out
}

/// Names that appear in related files (§6.2 `related`): each file of the set (the change's, or
/// the project's with `--all`) that declares names has them in each related file; or, with
/// `mention`, that text in one of them.
fn related(w: &World<'_>, t: &RelatedTarget, rule: &str) -> Vec<Finding> {
    use super::related::{NameReader, fill, has_word};
    let sel = w.globs(&t.files);
    let named = GlobList::new(&t.named);
    let in_set = |f: &str| {
        sel.has_include()
            && sel.matches(f)
            && named.matches(f.rsplit_once('/').map_or(f, |(_, n)| n))
    };
    let files: Vec<String> = if w.all() {
        w.project()
            .iter()
            .filter(|f| in_set(f) && w.exists(f))
            .cloned()
            .collect()
    } else {
        w.existing().filter(|f| in_set(f)).cloned().collect()
    };
    let reader = NameReader::of(&t.names);
    let exists = |p: &str| w.exists(p);
    let fill = |tpl: &str, f: &str| fill(tpl, f, &t.package, &exists);
    let comments = if t.comments {
        forge_packs::files::comment_table(Some(w.inv.root()))
    } else {
        Vec::new()
    };
    // a related file's text, its comment lines left out
    let text_of = |p: &str| -> Option<String> {
        let text = w.now(p)?;
        let prefixes = forge_packs::files::comment_prefixes(&comments, p);
        Some(
            text.lines()
                .filter(|l| {
                    let l = l.trim_start();
                    !prefixes.iter().any(|c| l.starts_with(c.as_str()))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    let rel = &t.related;
    let same = GlobList::new(&w.inv.roles.expand(&rel.files));
    let related_of = |f: &str| -> Vec<String> {
        match &rel.same {
            Some(key) => {
                let mine = fill(key, f);
                w.project()
                    .iter()
                    .filter(|x| same.has_include() && same.matches(x) && w.exists(x))
                    .filter(|x| fill(key, x) == mine)
                    .cloned()
                    .collect()
            }
            None => rel.templates.iter().map(|x| fill(x, f)).collect(),
        }
    };
    let dir_of = |f: &str| f.rsplit_once('/').map_or("", |(d, _)| d).to_string();
    let vars = |f: &str, related: &str| -> Vec<(&'static str, String)> {
        vec![
            ("file", f.to_string()),
            ("dir", dir_of(f)),
            ("stem", fill("{stem}", f)),
            ("related", related.to_string()),
        ]
    };
    let says = |vars: &[(&'static str, String)]| {
        let v: Vec<(&str, &str)> = vars.iter().map(|(k, x)| (*k, x.as_str())).collect();
        fill_with(&t.says, &v)
    };
    let mut out = Vec::new();
    for f in files {
        let Some(now) = w.now(&f) else { continue };
        let base = if w.all() {
            None
        } else {
            w.inv
                .base_copy(&f)
                .and_then(|b| std::fs::read_to_string(b).ok())
        };
        let names = reader.names(&now, base.as_deref());
        if names.is_empty() {
            continue;
        }
        let related = related_of(&f);
        match &t.mention {
            // the file's mention in one of its related files
            Some(m) => {
                let Some(first) = related.first() else {
                    continue;
                };
                if t.established {
                    // the first related file names another file of the set in this directory
                    let Some(text) = text_of(first) else { continue };
                    let d = dir_of(&f);
                    let others = w.project().iter().filter(|g| {
                        **g != f && dir_of(g) == d && in_set(g) && has_word(&text, &fill(m, g))
                    });
                    let mut in_use = false;
                    for g in others {
                        if w.now(g).is_some_and(|x| !reader.names(&x, None).is_empty()) {
                            in_use = true;
                            break;
                        }
                    }
                    if !in_use {
                        continue;
                    }
                }
                let mine = fill(m, &f);
                if related
                    .iter()
                    .any(|r| text_of(r).is_some_and(|x| has_word(&x, &mine)))
                {
                    continue;
                }
                for (name, line) in names {
                    let mut v = vars(&f, first);
                    v.push(("name", name));
                    out.push(Finding::error(rule, says(&v)).at(f.as_str(), Some(line)));
                }
            }
            // every name in each related file (the related file is not the change's: a finding
            // about the change as a whole)
            None => {
                for r in related.iter().filter(|r| w.exists(r)) {
                    let text = text_of(r).unwrap_or_default();
                    let missing: Vec<&str> = names
                        .iter()
                        .filter(|(n, _)| !has_word(&text, n))
                        .map(|(n, _)| n.as_str())
                        .collect();
                    if !missing.is_empty() {
                        let mut v = vars(&f, r);
                        v.push(("missing", missing.join(", ")));
                        out.push(Finding::error(rule, says(&v)));
                    }
                }
            }
        }
    }
    out
}

/// `forge_files`: the running rule's file targets on the change.
fn files(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    let Some(rule) = inv.check.as_ref().map(|c| c.rule.clone()) else {
        inv.note(
            NoteKind::ForgeFailure,
            "forge_files runs a rule's file targets, and knows no rule here",
        );
        return 0;
    };
    if rule.enforce.iter().any(forge_packs::files::self_attributed) {
        // compared with the base here: its findings are the change's as they are
        inv.cx.mark_attributed();
    }
    let w = World::new(inv);
    let id = inv.rule();
    let mut report = Report::default();
    let mut hints: Vec<String> = Vec::new();
    let mut placed: Vec<(String, String, bool)> = Vec::new();
    for t in &rule.enforce {
        match t {
            Target::Pair(p) if p.companion.is_some() => {
                report.findings.extend(companion(&w, p, id));
            }
            Target::Pair(p) => {
                let (found, hint) = pair(&w, p, id);
                if !found.is_empty()
                    && let Some(h) = hint
                    && !hints.contains(&h)
                {
                    hints.push(h);
                }
                report.findings.extend(found);
            }
            Target::Immutable(m) => report.findings.extend(immutable(&w, m, id)),
            Target::Related(r) => report.findings.extend(related(&w, r, id)),
            Target::Forbidden(f) => {
                for (at, m, own) in forbidden(&w, f) {
                    // a path an earlier target placed a finding at is not placed again
                    if !placed.iter().any(|(p, _, _)| *p == at) {
                        placed.push((at, m, own));
                    }
                }
            }
            _ => {}
        }
    }
    // a finding under a directory that has one is that directory's
    let dirs: Vec<String> = placed
        .iter()
        .filter(|(p, _, _)| p.ends_with('/'))
        .map(|(p, _, _)| p.clone())
        .collect();
    for (at, m, own) in placed {
        if dirs.iter().any(|d| *d != at && at.starts_with(d.as_str())) {
            continue;
        }
        let f = Finding::error(id, m);
        report.findings.push(if own {
            f.at(at, Some(0))
        } else {
            f.at(at, None)
        });
    }
    // the texts' `{<data>[<fact>].<key>}`, from the root's facts
    for f in &mut report.findings {
        f.message = fact_data(inv.root(), &f.message);
    }
    for h in &mut hints {
        *h = fact_data(inv.root(), h);
    }
    report
        .findings
        .retain(|f| !super::keys::accepted(&inv.ctx.accepted, f));
    let fails = report.fails();
    let mut buf = Vec::new();
    let code = finish(inv, report, &mut buf);
    let _ = out.write_all(&buf);
    if fails {
        for h in hints {
            let _ = writeln!(out, "{h}");
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_name_data_by_a_fact() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("package.json"), "{\"name\": \"x\"}\n").unwrap();
        let t = "run {lock[js.pm].exec} changeset";
        assert_eq!(fact_data(d.path(), t), "run npx changeset");
        std::fs::write(d.path().join("bun.lock"), "{}\n").unwrap();
        assert_eq!(fact_data(d.path(), t), "run bunx changeset");
        assert_eq!(fact_data(d.path(), "no {file} here"), "no {file} here");
    }

    fn lines(c: Compare, text: &str) -> Vec<String> {
        Lines::of(&c, std::path::Path::new(".")).read("x.ts", Some(text))
    }

    #[test]
    fn compare_leaves_out_lines_and_blocks() {
        let c = Compare {
            skip: vec![r"^\s*//".into()],
            comments: false,
            blocks: vec![
                forge_packs::files::Block {
                    from: r"^\s*/\*".into(),
                    through: Some(r"\*/".into()),
                    until: None,
                    balance: None,
                },
                forge_packs::files::Block {
                    from: r"relations\(".into(),
                    through: None,
                    until: None,
                    balance: Some("()".into()),
                },
            ],
            only: None,
            indent: true,
        };
        let text = "/* a\n b */\nconst a = 1;\n// c\n/* d */\nx = relations(u, () => ({\n  p: 1,\n}));\n  y = 2;\n";
        assert_eq!(lines(c, text), ["const a = 1;", "y = 2;"]);
    }

    #[test]
    fn until_keeps_the_line_that_ends_the_block() {
        let c = Compare {
            blocks: vec![forge_packs::files::Block {
                from: r"(?i)^#+\s+status\s*$".into(),
                through: None,
                until: Some("^#".into()),
                balance: None,
            }],
            ..Compare::default()
        };
        let text = "# T\n## Status\n\nAccepted\n## Decision\nX\n";
        assert_eq!(lines(c, text), ["# T", "## Decision", "X"]);
    }

    #[test]
    fn templates_and_lists() {
        assert_eq!(
            fill("{dir}/.dockerignore", "Dockerfile", ""),
            ".dockerignore"
        );
        assert_eq!(
            fill("{file}.dockerignore", "api/Dockerfile", "api"),
            "api/Dockerfile.dockerignore"
        );
        assert_eq!(dir_of("a/b/c"), "a/b");
        assert_eq!(dir_of("c"), "");
        let four: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        assert_eq!(few(&four), "a, b, c and 1 more");
    }
}

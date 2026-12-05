//! `docs-mentions`: when no documentation file changed, the lines of the documentation (the role `docs`) that
//! mention an identifier whose definition the change removed or changed, where docs reference code: an inline code
//! span, a fenced code block, or a qualified name in the text; never a word of the prose. A removed parameter counts
//! in a fenced block only where code uses it (`name=`, `name(`, `.name`): common words fill configuration and shell
//! examples. The code compares with the base itself, so its one candidate is taken as it is.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use forge_sdk::action::{ActionResponse, Attribution, Location, Nowhere};
use forge_sdk::{Registry, kind};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::support::text::{has_word, occurrences};
use crate::support::{Answer, Call, candidate, regex, respond};

/// The data the code reads.
const DATA: &str = "docs-mentions";

/// The role of test files: their identifiers are not documented.
const TESTS: &str = "test-files";

/// The role of documentation files.
const DOCS: &str = "docs";

/// How many mentions the candidate lists.
const SHOWN: usize = 5;

/// The shortest identifier worth looking for.
const MIN_LEN: usize = 4;

/// Registers `docs-mentions`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("docs-mentions", |req, ports| respond(req, ports, check)).data::<Data>(DATA);
}

/// `data/docs-mentions.yaml`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Data {
    /// The common names that are no identifier worth a mention.
    #[serde(default)]
    common: Vec<String>,
}

/// The language a changed file's definitions are read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    Python,
    Script,
}

impl Lang {
    /// The language of a path, by its extension.
    fn of(path: &str) -> Option<Lang> {
        let ext = path.rsplit_once('.').map(|(_, e)| e)?;
        match ext {
            "py" | "pyi" => Some(Lang::Python),
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(Lang::Script),
            _ => None,
        }
    }
}

/// Which side of the change a line is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Removed,
    Added,
}

fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    let Some(change) = call.change() else { return Ok(ActionResponse::ran(found, Attribution::SelfAttributed)) };
    let docs = call.role(DOCS)?;
    if change.changed.iter().any(|f| docs.contains(f)) {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    }
    let data: Data = call.data(DATA)?;
    let common: HashSet<String> = data.common.into_iter().collect();
    let ids = changed_ids(call, &common)?;
    if ids.ids.is_empty() {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    }
    let mut hits = Vec::new();
    for f in docs {
        let Some(text) = call.read(f)? else { continue };
        if !ids.ids.iter().any(|id| text.contains(id.as_str())) {
            continue;
        }
        hits.extend(mentions(&text, &ids).into_iter().map(|(line, id)| format!("{f}:{line} {id}")));
    }
    if !hits.is_empty() {
        let mut msg =
            String::from("These docs mention identifiers you changed; check they still describe the behaviour:");
        for h in hits.iter().take(SHOWN) {
            msg.push_str("\n  - ");
            msg.push_str(h);
        }
        if hits.len() > SHOWN {
            msg.push_str(&format!("\n  (and {} more)", hits.len() - SHOWN));
        }
        found.push(candidate(Location::Nowhere(Nowhere::Nowhere), msg, call.severity()));
    }
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// The lines (from 1) of a doc's text that mention a changed identifier, with the identifier.
fn mentions<'i>(text: &str, ids: &'i ChangedIds) -> Vec<(usize, &'i str)> {
    let mut out = Vec::new();
    let mut fence = false;
    for (i, l) in text.lines().enumerate() {
        if regex!(r"^[ \t]*(```|~~~)").is_match(l) {
            fence = !fence;
            continue;
        }
        let hit = ids.ids.iter().find(|id| {
            if fence {
                if ids.params.contains(*id) { in_code(l, id) } else { has_word(l, id) }
            } else {
                has_word(&split_ticks(l, true), id) || qualified(&split_ticks(l, false), id)
            }
        });
        if let Some(id) = hit {
            out.push((i + 1, id.as_str()));
        }
    }
    out
}

/// The identifiers the change removed, renamed or changed the existing definition of, and the ones of them that
/// are parameters only.
struct ChangedIds {
    ids: BTreeSet<String>,
    params: HashSet<String>,
}

/// The definitions removed and added by the change, each as `(identifier, line text)`, and the parameters.
#[derive(Default)]
struct Defs {
    removed: HashSet<(String, String)>,
    added: HashSet<(String, String)>,
    params_removed: HashSet<String>,
    params_added: HashSet<String>,
}

impl Defs {
    fn def(&mut self, side: Side, id: String, line: &str) {
        let k = (id, line.to_owned());
        match side {
            Side::Removed => self.removed.insert(k),
            Side::Added => self.added.insert(k),
        };
    }

    fn param(&mut self, side: Side, id: String) {
        match side {
            Side::Removed => self.params_removed.insert(id),
            Side::Added => self.params_added.insert(id),
        };
    }
}

/// Python `def`, `class`, annotated names and module-level assignments; TypeScript and JavaScript exported
/// declarations, optional properties, typed members and methods with a modifier. A name counts when a definition
/// line of it was removed and not added back as it was; a parameter only when it is gone from the function.
/// Private (`_x`), short and common names are dropped.
fn changed_ids(call: &Call<'_>, common: &HashSet<String>) -> Result<ChangedIds, crate::support::ExtError> {
    let keep = |id: &str| id.len() >= MIN_LEN && !id.starts_with('_') && !common.contains(id);
    let tests = call.role(TESTS)?;
    let deleted = call.change().map(|c| c.deleted.as_slice()).unwrap_or_default();
    let mut defs = Defs::default();
    let mut seen = BTreeSet::new();
    for f in call.files().iter().chain(deleted) {
        if !seen.insert(f.as_str()) || tests.contains(f) {
            continue;
        }
        let Some(lang) = Lang::of(f) else { continue };
        let before = call.before(f)?.unwrap_or_default();
        let now = call.read(f)?.unwrap_or_default();
        for (side, line) in diff_lines(&before, &now) {
            let t = line.trim_start_matches([' ', '\t']).trim_end_matches([' ', '\t', '\r']);
            if t.is_empty() {
                continue;
            }
            match lang {
                Lang::Python => python_defs(side, line, t, &keep, &mut defs),
                Lang::Script => script_defs(side, t, &keep, &mut defs),
            }
        }
    }
    let mut ids: BTreeSet<String> =
        defs.removed.iter().filter(|k| !defs.added.contains(*k)).map(|(id, _)| id.clone()).collect();
    let params: HashSet<String> =
        defs.params_removed.iter().filter(|p| !defs.params_added.contains(*p) && !ids.contains(*p)).cloned().collect();
    ids.extend(params.iter().cloned());
    Ok(ChangedIds { ids, params })
}

/// The definitions of one changed Python line (`line` as written, `t` trimmed).
fn python_defs(side: Side, line: &str, t: &str, keep: &dyn Fn(&str) -> bool, defs: &mut Defs) {
    if t.starts_with('#') {
        return;
    }
    let mut def = |id: String| {
        if keep(&id) {
            defs.def(side, id, t);
        }
    };
    if let Some(m) = regex!(r"^(?:async[ \t]+)?def[ \t]+").find(t) {
        let s = &t[m.end()..];
        def(ident(s));
        if let Some(i) = s.find('(') {
            for p in s[i + 1..].split(',') {
                let p = p.trim_start_matches([' ', '\t', '*']);
                if regex!(r"^[A-Za-z_]").is_match(p) {
                    let id = ident(p);
                    if keep(&id) {
                        defs.param(side, id);
                    }
                }
            }
        }
    } else if let Some(s) = t.strip_prefix("class") {
        if s.starts_with([' ', '\t']) {
            def(ident(s));
        }
    } else if let Some(c) = regex!(r"^[A-Za-z_][A-Za-z0-9_]*[ \t]*:[ \t]*([^ \t=].*)$").captures(t) {
        let r = &c[1];
        if r.contains('=')
            || regex!(r"^[A-Za-z_][A-Za-z0-9_.]*(\[.*)?([ \t]*\|[ \t]*[^ \t]+)*[ \t]*,?$").is_match(r)
        {
            def(ident(t));
        }
    } else if regex!(r"^[A-Za-z_][A-Za-z0-9_]*[ \t]*=[^=]").is_match(line) {
        def(ident(line));
    }
}

/// The definitions of one changed TypeScript or JavaScript line (trimmed).
fn script_defs(side: Side, t: &str, keep: &dyn Fn(&str) -> bool, defs: &mut Defs) {
    if regex!(r"^(//|/\*|\*)").is_match(t) {
        return;
    }
    let id = if regex!(r"^export[ \t]").is_match(t) {
        let s = regex!(r"^export[ \t]+((default|declare|abstract|async)[ \t]+)*").replace(t, "");
        regex!(r"^(function\*?|class|const|let|var|type|interface|enum|namespace)[ \t]")
            .is_match(&s)
            .then(|| ident(&regex!(r"^[a-z]+\*?[ \t]+").replace(&s, "")))
    } else if regex!(r"^(readonly[ \t]+)?[A-Za-z_$][A-Za-z0-9_$]*\?[ \t]*:").is_match(t)
        || regex!(r"^(readonly[ \t]+)?[A-Za-z_$][A-Za-z0-9_$]*[ \t]*:.*;$").is_match(t)
    {
        Some(ident(&regex!(r"^readonly[ \t]+").replace(t, "")))
    } else if regex!(r"^((public|static|async|get|set|override)[ \t]+)+[A-Za-z_$][A-Za-z0-9_$]*[ \t]*[(<]").is_match(t) {
        Some(ident(&regex!(r"^((public|static|async|get|set|override)[ \t]+)+").replace(t, "")))
    } else {
        None
    };
    if let Some(id) = id.filter(|id| keep(id)) {
        defs.def(side, id, t);
    }
}

/// The lines the change removed and added: each line of `before` not matched by one of `now` (as many times as
/// it occurs), and the reverse. A file new or deleted in the change counts whole.
fn diff_lines<'t>(before: &'t str, now: &'t str) -> Vec<(Side, &'t str)> {
    let count = |text: &'t str| {
        let mut m: BTreeMap<&'t str, usize> = BTreeMap::new();
        for l in text.lines() {
            *m.entry(l).or_default() += 1;
        }
        m
    };
    let (mut old, mut new) = (count(before), count(now));
    let mut out = Vec::new();
    for l in before.lines() {
        match new.get_mut(l).filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None => out.push((Side::Removed, l)),
        }
    }
    for l in now.lines() {
        match old.get_mut(l).filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None => out.push((Side::Added, l)),
        }
    }
    out
}

/// The identifier at the start of `s`, after any leading non-identifier characters.
fn ident(s: &str) -> String {
    let s = s.trim_start_matches(|c: char| !(c.is_ascii_alphabetic() || c == '_' || c == '$'));
    s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$').collect()
}

/// `id` joined to another name by a dot: `module.id`, `Class.id`, `id.attr`.
fn qualified(s: &str, id: &str) -> bool {
    occurrences(s, id).any(|i| {
        let before: Vec<char> = s[..i].chars().rev().take(2).collect();
        let after: Vec<char> = s[i + id.len()..].chars().take(2).collect();
        (before.first() == Some(&'.') && before.get(1).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_'))
            || (after.first() == Some(&'.') && after.get(1).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_'))
    })
}

/// A parameter name as code uses it: `name=`, `name(`, `.name`.
fn in_code(s: &str, id: &str) -> bool {
    occurrences(s, id)
        .any(|i| s[..i].ends_with('.') || s[i + id.len()..].trim_start_matches([' ', '\t']).starts_with(['=', '(']))
}

/// The parts of a line inside backticks (`inside`) or outside them (the prose).
fn split_ticks(s: &str, inside: bool) -> String {
    s.split('`').enumerate().filter(|(i, _)| (i % 2 == 1) == inside).map(|(_, p)| format!(" {p}")).collect()
}

//! Related files (§6.2 `related`, §6.4 `forge_related`): path templates filled from a file's
//! path, and the names a file declares. The templates, the name patterns and which files are
//! related are pack data; the engine knows placeholders, blocks and words.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use forge_core::NoteKind;
use forge_packs::files::{NameSource, Names};
use regex::Regex;
use serde::Deserialize;

use super::{Invocation, Registry};
use crate::scope::GlobList;

pub(super) fn register(r: &mut Registry) {
    r.register_raw("related", related);
}

/// The directory of a path ("" at the root).
fn dir_of(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |(d, _)| d)
}

fn name_of(p: &str) -> &str {
    p.rsplit_once('/').map_or(p, |(_, n)| n)
}

/// The file name without its last extension.
fn stem_of(p: &str) -> &str {
    let n = name_of(p);
    n.rsplit_once('.').map_or(n, |(s, _)| s)
}

/// The path below the outermost of the directories, from the file's own up, that each hold one
/// of `markers` (a package), without its extension: `experimental/client` for
/// `pkg/experimental/client.py` when `pkg/` and `pkg/experimental/` hold `__init__.py`.
pub fn module_of(path: &str, markers: &[String], exists: &dyn Fn(&str) -> bool) -> String {
    let mut d = dir_of(path).to_string();
    let mut m = stem_of(path).to_string();
    let mut top = String::new();
    while !d.is_empty() && markers.iter().any(|k| exists(&format!("{d}/{k}"))) {
        if !top.is_empty() {
            m = format!("{top}/{m}");
        }
        top = name_of(&d).to_string();
        d = dir_of(&d).to_string();
    }
    m
}

/// A template filled from `path`: `{file}`, `{dir}`, `{name}`, `{stem}`, `{module}`; empty
/// segments collapsed.
pub fn fill(t: &str, path: &str, markers: &[String], exists: &dyn Fn(&str) -> bool) -> String {
    let mut s = t
        .replace("{file}", path)
        .replace("{dir}", dir_of(path))
        .replace("{name}", name_of(path))
        .replace("{stem}", stem_of(path));
    if s.contains("{module}") {
        s = s.replace("{module}", &module_of(path, markers, exists));
    }
    s.split('/')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether `name` is a word of `text` (not next to a letter, a digit or `_`).
pub fn has_word(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(word)
            && !text[i + name.len()..].chars().next().is_some_and(word)
    })
}

/// A name source, compiled.
struct Source {
    within: Option<(Regex, End)>,
    pattern: Option<Regex>,
    has: Option<Regex>,
}

enum End {
    Through(Regex),
    Until(Regex),
    Balance(char, char),
}

fn count(l: &str, c: char) -> i64 {
    l.matches(c).count() as i64
}

impl Source {
    fn of(s: &NameSource) -> Option<Source> {
        let re = |x: &str| Regex::new(x).ok();
        let within = match &s.within {
            None => None,
            Some(b) => {
                let end = if let Some(t) = &b.through {
                    End::Through(re(t)?)
                } else if let Some(u) = &b.until {
                    End::Until(re(u)?)
                } else {
                    let mut cs = b.balance.as_deref()?.chars();
                    End::Balance(cs.next()?, cs.next()?)
                };
                Some((re(&b.from)?, end))
            }
        };
        Some(Source {
            within,
            pattern: s.pattern.as_deref().map(re).unwrap_or(None),
            has: s.has.as_deref().map(re).unwrap_or(None),
        })
    }

    /// The blocks of `lines`: their first and last line indexes.
    fn blocks(&self, lines: &[&str]) -> Vec<(usize, usize)> {
        let Some((from, end)) = &self.within else {
            return vec![(0, lines.len().saturating_sub(1))];
        };
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if !from.is_match(lines[i]) {
                i += 1;
                continue;
            }
            let start = i;
            let last = match end {
                End::Through(re) => (i..lines.len())
                    .find(|&j| re.is_match(lines[j]))
                    .unwrap_or(lines.len() - 1),
                End::Until(re) => (i + 1..lines.len())
                    .find(|&j| re.is_match(lines[j]))
                    .map_or(lines.len() - 1, |j| j - 1),
                End::Balance(o, c) => {
                    let mut depth = 0;
                    let mut j = i;
                    loop {
                        depth += count(lines[j], *o) - count(lines[j], *c);
                        if depth <= 0 || j + 1 == lines.len() {
                            break j;
                        }
                        j += 1;
                    }
                }
            };
            out.push((start, last));
            i = last.max(start) + 1;
        }
        out
    }

    /// The names of `lines`, with their 1-based line; None: the source does not apply.
    fn names(&self, lines: &[&str]) -> Option<Vec<(String, u32)>> {
        let blocks = self.blocks(lines);
        if self.within.is_some() && blocks.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for (a, b) in blocks {
            if lines.is_empty() {
                break;
            }
            match &self.pattern {
                Some(p) => {
                    for (i, l) in lines.iter().enumerate().take(b + 1).skip(a) {
                        for c in p.captures_iter(l) {
                            if let Some(m) = c.get(1) {
                                out.push((m.as_str().to_string(), i as u32 + 1));
                            }
                        }
                    }
                }
                None => {
                    let held = self
                        .has
                        .as_ref()
                        .is_none_or(|h| lines[a..=b].iter().any(|l| h.is_match(l)));
                    let name = self
                        .within
                        .as_ref()
                        .and_then(|(from, _)| from.captures(lines[a]))
                        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()));
                    if let (true, Some(n)) = (held, name) {
                        out.push((n, a as u32 + 1));
                    }
                }
            }
        }
        Some(out)
    }
}

/// A file's names, as `names` reads them.
pub struct NameReader {
    first: Vec<Source>,
    new: bool,
    known: Vec<Regex>,
}

impl NameReader {
    pub fn of(n: &Names) -> NameReader {
        NameReader {
            first: n.first.iter().filter_map(Source::of).collect(),
            new: n.new,
            known: n.known.iter().filter_map(|k| Regex::new(k).ok()).collect(),
        }
    }

    /// The names of `text` by the first source that applies, each once (its first line).
    fn read(&self, text: &str) -> Vec<(String, u32)> {
        let lines: Vec<&str> = text.lines().collect();
        let found = self
            .first
            .iter()
            .find_map(|s| s.names(&lines))
            .unwrap_or_default();
        let mut seen = BTreeSet::new();
        found
            .into_iter()
            .filter(|(n, _)| seen.insert(n.clone()))
            .collect()
    }

    /// The names a file declares now; with `new`, those its base copy (`base`, None: it had
    /// none) did not have, by any source or `known`.
    pub fn names(&self, now: &str, base: Option<&str>) -> Vec<(String, u32)> {
        let mut names = self.read(now);
        if self.new {
            let then: BTreeSet<String> = match base {
                None => BTreeSet::new(),
                Some(b) => {
                    let lines: Vec<&str> = b.lines().collect();
                    let mut t: BTreeSet<String> = self
                        .first
                        .iter()
                        .filter_map(|s| s.names(&lines))
                        .flatten()
                        .map(|(n, _)| n)
                        .collect();
                    for k in &self.known {
                        for l in &lines {
                            for c in k.captures_iter(l) {
                                if let Some(m) = c.get(1) {
                                    t.insert(m.as_str().to_string());
                                }
                            }
                        }
                    }
                    t
                }
            };
            names.retain(|(n, _)| !then.contains(n));
        }
        names
    }
}

/// An entry of the builtin data `related`: the files whose related files it says (`named`:
/// their file names), the templates, and whether files of the set edited during the turn count.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    named: Vec<String>,
    related: Vec<String>,
    #[serde(default)]
    turn: bool,
}

/// `forge_related <tool> <file>…`: the related files of the given files that exist, as the
/// builtin data `related` says for `tool` (each file by the first entry whose `named` its file
/// name matches; a template with a glob lists the project's files it matches); at Stop also the
/// files of a `turn` entry edited during the turn (even when the edit was reverted). Sorted, one
/// per line: data for the command around the call (`set -- $(forge_related pytest {files})`).
fn related(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    let Some(tool) = inv.args.first() else {
        inv.note(
            NoteKind::ForgeFailure,
            "usage: forge_related <tool> <file>…",
        );
        return 2;
    };
    let entries: Vec<Entry> = match forge_packs::builtin_data::entry::<Vec<Entry>>(
        "related",
        tool,
        Some(inv.root()),
    ) {
        Ok(Some(e)) => e,
        Ok(None) => {
            inv.note(
                    NoteKind::ForgeFailure,
                    format!("forge_related: no related files of {tool:?} in the builtin data (builtins/related.yaml)"),
                );
            return 0;
        }
        Err(e) => {
            inv.note(NoteKind::ForgeFailure, format!("forge_related: {e}"));
            return 0;
        }
    };
    let root = inv.cwd.clone();
    let exists = |p: &str| root.join(p).is_file();
    let named: Vec<GlobList> = entries.iter().map(|e| GlobList::new(&e.named)).collect();
    let entry_of = |f: &str| {
        named
            .iter()
            .position(|g| g.has_include() && g.matches(name_of(f)))
    };
    let mut project: Option<Vec<String>> = None;
    let mut found = BTreeSet::new();
    if inv.turn()
        && let Some(t) = inv
            .snapshot
            .as_ref()
            .and_then(|s| std::fs::read_to_string(s.join("touched")).ok())
    {
        for f in t.lines() {
            if entry_of(f).is_some_and(|i| entries[i].turn) && exists(f) {
                found.insert(f.to_string());
            }
        }
    }
    for f in &inv.args[1..] {
        let Some(i) = entry_of(f) else { continue };
        for t in &entries[i].related {
            let p = fill(t, f, &[], &exists);
            if p.contains(['*', '?', '[', '{']) {
                let files = project.get_or_insert_with(|| project_files(&root));
                let g = GlobList::new(std::slice::from_ref(&p));
                found.extend(files.iter().filter(|x| g.matches(x)).cloned());
            } else if exists(&p) {
                found.insert(p);
            }
        }
    }
    for f in found {
        let _ = writeln!(out, "{f}");
    }
    0
}

/// The project's files (tracked, and untracked but not ignored) below `dir`.
fn project_files(dir: &Path) -> Vec<String> {
    let out = crate::change::Git::new(dir)
        .run(&["ls-files", "-z", "-co", "--exclude-standard"])
        .unwrap_or_default();
    crate::change::split_z(&out).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_packs::files::Block;

    #[test]
    fn templates_fill_from_the_path() {
        let markers = ["__init__.py".to_string()];
        let pkgs = ["pkg/__init__.py", "pkg/sub/__init__.py"];
        let exists = |p: &str| pkgs.contains(&p);
        let f = |t: &str, p: &str| fill(t, p, &markers, &exists);
        assert_eq!(
            f("tests/**/test_{name}", "src/a/foo.py"),
            "tests/**/test_foo.py"
        );
        assert_eq!(
            f("{dir}/__init__.py", "app/models/user.py"),
            "app/models/__init__.py"
        );
        assert_eq!(f("{dir}/{stem}.pyi", "x.py"), "x.pyi");
        assert_eq!(f("{module}", "pkg/sub/client.py"), "sub/client");
        assert_eq!(f("{module}", "loose/client.pyi"), "client");
    }

    #[test]
    fn names_by_the_first_source_that_applies() {
        let all = NameSource {
            within: Some(Block {
                from: r"^__all__\s*=".into(),
                through: Some(r"[\])]".into()),
                until: None,
                balance: None,
            }),
            pattern: Some(r#"["']([A-Za-z_]\w*)["']"#.into()),
            has: None,
        };
        let defs = NameSource {
            within: None,
            pattern: Some(r"^(?:def|class)\s+([A-Za-z]\w*)".into()),
            has: None,
        };
        let r = NameReader::of(&Names {
            first: vec![all, defs],
            new: true,
            known: vec![r"^(?:def|class)\s+([A-Za-z_]\w*)".into()],
        });
        let names = |now: &str, base: Option<&str>| -> Vec<String> {
            r.names(now, base).into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(
            names("def a():\n    pass\nclass B:\n    pass\n", None),
            ["a", "B"]
        );
        assert_eq!(
            names(
                "__all__ = [\n  'x',\n  'y',\n]\ndef a(): pass\n",
                Some("__all__ = ['x']\n")
            ),
            ["y"]
        );
        // a private name the base defined is not new
        assert!(names("__all__ = ['_x']\n", Some("def _x(): pass\n")).is_empty());

        let tables = NameSource {
            within: Some(Block {
                from: r"^class\s+([A-Za-z_]\w*)".into(),
                through: None,
                until: Some(r"^[^ \t#\r]".into()),
                balance: None,
            }),
            pattern: None,
            has: Some(r"^\s+__tablename__\s*[:=]".into()),
        };
        let r = NameReader::of(&Names {
            first: vec![tables],
            new: false,
            known: vec![],
        });
        assert_eq!(
            r.names(
                "class A(Base):\n    __tablename__ = 'a'\n\nclass Mixin:\n    x = 1\nclass C(Base):\n    __tablename__ = 'c'\n",
                None
            ),
            [("A".to_string(), 1), ("C".to_string(), 6)]
        );
    }

    #[test]
    fn words_are_whole() {
        assert!(has_word("from .user import User", "user"));
        assert!(!has_word("from .users import User", "user"));
        assert!(!has_word("x_user = 1", "user"));
    }
}

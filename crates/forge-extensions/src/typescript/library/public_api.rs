//! Public names of an npm library are not removed without a deprecation: names exported by the
//! package's entry points (package.json exports, main, module, types) in the base are still
//! exported; a name that became an alias of another export carries a `/** @deprecated */` JSDoc
//! comment.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use forge_core::Report;
use forge_core::builtin::BuiltinCtx;
use serde_json::Value;

use forge_check::scope::GlobList;
use forge_helpers::util::{Change, at, regex_static};

const MAJOR: &str =
    "if the removal is intended for a major version, ask the user to accept this change";

/// `forge_public_api_ts`: exported names keep a deprecation.
pub fn public_api(ctx: &BuiltinCtx, tests: &GlobList) -> Report {
    let ch = Change::new(ctx);
    let mut r = Report::default();
    npm(&ch, &ctx.rule, &mut r, tests);
    r
}

// ---------------------------------------------------------------- npm

const SOURCE: &[&str] = &[".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".jsx"];

/// `path.normalize` for a relative path: `.` and `..` resolved, `./` dropped.
fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = vec![];
    let abs = p.starts_with('/');
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|l| *l != "..") {
                    out.pop();
                } else if !abs {
                    out.push("..");
                }
            }
            x => out.push(x),
        }
    }
    let s = out.join("/");
    if abs {
        format!("/{s}")
    } else if s.is_empty() {
        ".".into()
    } else {
        s
    }
}

struct Js<'a> {
    ch: &'a Change<'a>,
    has_base: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum When {
    Now,
    Base,
}

#[derive(Debug, Clone)]
struct Export {
    file: String,
    line: usize,
    at: Option<usize>,
    spec: Option<usize>,
    of: Option<String>,
}

impl Js<'_> {
    fn exists(&self, p: &str) -> bool {
        self.ch.exists(p)
    }

    fn read(&self, p: &str, when: When) -> Option<String> {
        match when {
            When::Now => self.ch.now(p),
            When::Base => {
                if !self.ch.is_changed(p) {
                    return self.ch.now(p);
                }
                if !self.ch.in_base(p) || !self.has_base {
                    return None;
                }
                self.ch.base_copy(p)
            }
        }
    }

    /// Source files of the package's entry points.
    fn entries(&self, pkg: &Value) -> Vec<String> {
        let mut targets: Vec<String> = vec![];
        fn walk(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) => out.push(s.clone()),
                Value::Object(m) => {
                    for (k, x) in m {
                        if k != "./package.json" {
                            walk(x, out);
                        }
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        walk(x, out);
                    }
                }
                _ => {}
            }
        }
        if let Some(e) = pkg.get("exports") {
            walk(e, &mut targets);
        }
        for k in ["source", "main", "module", "types", "typings"] {
            if let Some(e) = pkg.get(k) {
                walk(e, &mut targets);
            }
        }
        let mut out: Vec<String> = vec![];
        let ext_re = regex_static(r"\.d\.[cm]?ts$|\.[cm]?[jt]sx?$");
        let build_re = regex_static(r"^(dist|lib|build|out|esm|cjs|es|types)/");
        for t in targets {
            if t.contains('*') {
                continue;
            }
            let p = normalize(&t);
            let p = p.strip_prefix("./").unwrap_or(&p).to_owned();
            let stem = ext_re.replace(&p, "").into_owned();
            let mut stems: Vec<String> = vec![];
            for s in [
                stem.clone(),
                build_re.replace(&stem, "src/").into_owned(),
                build_re.replace(&stem, "").into_owned(),
            ] {
                if !stems.contains(&s) {
                    stems.push(s);
                }
            }
            for s in stems {
                for ext in SOURCE {
                    let c = format!("{s}{ext}");
                    if self.exists(&c)
                        && !regex_static(r"\.d\.[cm]?ts$").is_match(&c)
                        && !out.contains(&c)
                    {
                        out.push(c);
                    }
                }
            }
        }
        out
    }

    fn resolve(&self, from: &str, spec: &str) -> Option<String> {
        if !spec.starts_with('.') {
            return None;
        }
        let dir = Path::new(from)
            .parent()
            .and_then(|d| d.to_str())
            .unwrap_or("");
        let joined = if dir.is_empty() {
            spec.to_owned()
        } else {
            format!("{dir}/{spec}")
        };
        let base = regex_static(r"\.[cm]?jsx?$")
            .replace(&normalize(&joined), "")
            .into_owned();
        let cands = SOURCE.iter().map(|e| format!("{base}{e}")).chain(
            SOURCE
                .iter()
                .map(|e| normalize(&format!("{base}/index{e}"))),
        );
        cands
            .into_iter()
            .find(|c| self.exists(c) || self.ch.is_changed(c))
    }

    /// The exports of a module (`export *` followed through relative modules).
    fn exports_of(
        &self,
        file: &str,
        when: When,
        seen: &mut HashSet<String>,
    ) -> Vec<(String, Export)> {
        let mut out: Vec<(String, Export)> = vec![];
        if !seen.insert(file.to_owned()) {
            return out;
        }
        let Some(raw) = self.read(file, when) else {
            return out;
        };
        let text = strip_comments(&raw);
        let has = |out: &Vec<(String, Export)>, n: &str| out.iter().any(|(k, _)| k == n);
        let decl = regex_static(
            r"\bexport\s+(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(?:function\*?|class|const|let|var|enum|interface|type|namespace)\s+([A-Za-z_$][\w$]*)",
        );
        for m in decl.captures_iter(&text) {
            let whole = m.get(0).expect("match");
            let name = m[1].to_owned();
            if has(&out, &name) {
                continue;
            }
            let rest = text[whole.end()..].split('\n').next().unwrap_or("");
            let of = if regex_static(r"\b(const|let|var)\s+[\w$]+$").is_match(whole.as_str()) {
                regex_static(r"^\s*(?::[^=]+)?=\s*([A-Za-z_$][\w$]*)\s*;?\s*$")
                    .captures(rest)
                    .map(|c| c[1].to_owned())
            } else {
                None
            };
            out.push((
                name,
                Export {
                    file: file.to_owned(),
                    line: line_at(&text, whole.start()),
                    at: Some(whole.start()),
                    spec: None,
                    of,
                },
            ));
        }
        for m in regex_static(r"\bexport\s+default\b").find_iter(&text) {
            if !has(&out, "default") {
                out.push((
                    "default".into(),
                    Export {
                        file: file.to_owned(),
                        line: line_at(&text, m.start()),
                        at: None,
                        spec: None,
                        of: None,
                    },
                ));
            }
        }
        let braces =
            regex_static(r#"\bexport\s+(?:type\s+)?\{([^}]*)\}(?:\s*from\s*["']([^"']+)["'])?"#);
        for m in braces.captures_iter(&text) {
            let whole = m.get(0).expect("match");
            let mut off = whole.start() + whole.as_str().find('{').unwrap_or(0) + 1;
            let _via = m.get(2).and_then(|f| self.resolve(file, f.as_str()));
            for part in m[1].split(',') {
                let spec = off + part.len() - part.trim_start().len();
                off += part.len() + 1;
                let p = part.trim();
                let p = regex_static(r"^type\s+").replace(p, "");
                let p = p.as_ref();
                if p.is_empty() {
                    continue;
                }
                let mut it = regex_static(r"\s+as\s+").splitn(p, 2);
                let local = it.next().unwrap_or("").trim().to_owned();
                let name = it.next().map_or(local.clone(), |x| x.trim().to_owned());
                if !has(&out, &name) {
                    let of = (local != name && name != "default").then(|| local.clone());
                    out.push((
                        name,
                        Export {
                            file: file.to_owned(),
                            line: line_at(&text, whole.start()),
                            at: Some(whole.start()),
                            spec: Some(spec),
                            of,
                        },
                    ));
                }
            }
        }
        for m in
            regex_static(r"\bexport\s+\*\s+as\s+([A-Za-z_$][\w$]*)\s+from").captures_iter(&text)
        {
            let name = m[1].to_owned();
            if !has(&out, &name) {
                out.push((
                    name,
                    Export {
                        file: file.to_owned(),
                        line: line_at(&text, m.get(0).expect("match").start()),
                        at: None,
                        spec: None,
                        of: None,
                    },
                ));
            }
        }
        for m in regex_static(r#"\bexport\s+\*\s+from\s*["']([^"']+)["']"#).captures_iter(&text) {
            let Some(target) = self.resolve(file, &m[1]) else {
                continue;
            };
            for (name, info) in self.exports_of(&target, when, seen) {
                if name != "default" && !has(&out, &name) {
                    out.push((name, info));
                }
            }
        }
        out
    }

    /// A JSDoc block right before offset `at` of `file` (now) that has @deprecated.
    fn deprecated_doc(&self, file: &str, at: usize) -> bool {
        let raw = self.ch.now(file).unwrap_or_default();
        let at = floor_char(&raw, at.min(raw.len()));
        let before = raw[..at].trim_end();
        if !before.ends_with("*/") {
            return false;
        }
        before
            .rfind("/**")
            .is_some_and(|open| regex_static(r"@deprecated\b").is_match(&before[open..]))
    }
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn line_at(text: &str, index: usize) -> usize {
    text[..index].matches('\n').count() + 1
}

/// Comments blanked, positions kept (the regexes of public_api.mjs).
fn strip_comments(t: &str) -> String {
    let blank = |m: &str| -> String {
        m.chars()
            .map(|c| {
                if c == '\n' {
                    "\n".to_owned()
                } else {
                    " ".repeat(c.len_utf8())
                }
            })
            .collect()
    };
    let s = regex_static(r"(?s)/\*.*?\*/").replace_all(t, |c: &regex::Captures| blank(&c[0]));
    regex_static(r#"(^|[^:"'`\\])(//[^\n]*)"#)
        .replace_all(&s, |c: &regex::Captures| {
            format!("{}{}", &c[1], blank(&c[2]))
        })
        .into_owned()
}

fn npm(ch: &Change, rule: &str, r: &mut Report, tests: &GlobList) {
    let js = Js {
        ch,
        has_base: ch.base.is_some_and(Path::is_dir),
    };
    let Some(pkg) = ch
        .now("package.json")
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return;
    };
    let base_pkg = js
        .read("package.json", When::Base)
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or(pkg);
    for entry in js.entries(&base_pkg) {
        let was = js.exports_of(&entry, When::Base, &mut HashSet::new());
        let now = js.exports_of(&entry, When::Now, &mut HashSet::new());
        let now_map: HashMap<&str, &Export> = now.iter().map(|(k, v)| (k.as_str(), v)).collect();
        let was_map: HashMap<&str, &Export> = was.iter().map(|(k, v)| (k.as_str(), v)).collect();
        for (name, info) in &was {
            // test files (the role `test-files`) are no package's API
            if tests.matches(&info.file) {
                continue;
            }
            match now_map.get(name.as_str()) {
                None => r.findings.push(at(rule, &info.file, 0, format!(
                    "{name} was exported by the package entry {entry} and is gone: keep it exported as a /** @deprecated Use <new name> */ alias; {MAJOR}"
                ))),
                Some(cur) => {
                    let renamed = cur.of.as_deref().is_some_and(|o| now_map.contains_key(o));
                    let was_alias = info.of.as_deref().is_some_and(|o| was_map.contains_key(o));
                    let documented = cur.at.is_some_and(|a| js.deprecated_doc(&cur.file, a))
                        || cur.spec.is_some_and(|s| js.deprecated_doc(&cur.file, s));
                    if renamed && !was_alias && !documented {
                        r.findings.push(at(rule, &cur.file, cur.line, format!(
                            "{name} is now an alias of another export: mark it /** @deprecated Use <new name> */ so its users see the rename"
                        )));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_blanked() {
        assert_eq!(
            strip_comments("a /* x\ny */ b // c\n"),
            "a     \n     b     \n"
        );
        assert_eq!(normalize("./dist/../src/index.js"), "src/index.js");
    }
}

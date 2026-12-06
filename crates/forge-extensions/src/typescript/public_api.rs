//! `public-api-ts` (pack `typescript/library`): names exported by the package's entry points (`package.json`
//! `exports`, `main`, `module`, `types`, mapped from a build directory to `src/`; `export *` followed through
//! relative modules) in the base are still exported, and a name that became an alias of another export carries a
//! `/** @deprecated */` JSDoc comment. The code compares with the base itself.

use std::collections::{HashMap, HashSet};

use forge_sdk::action::{ActionResponse, Attribution};
use forge_sdk::{Registry, kind};
use serde_json::Value;

use crate::support::text::{dir_of, line_no};
use crate::support::{Answer, Call, ExtError, regex, respond};

/// The role of test files: no package's API.
const TEST_FILES: &str = "test-files";

/// What the person may do about a removal.
const MAJOR: &str = "if the removal is intended for a major version, ask the user to accept this change";

/// The source extensions an entry point's stem is completed with, in order.
const SOURCE: &[&str] = &[".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".jsx"];

/// Registers `public-api-ts`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("public-api-ts", |req, ports| respond(req, ports, check));
}

fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    if call.change().is_none() {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    }
    let tests = call.role(TEST_FILES)?;
    let js = Js { call };
    let Some(pkg) = call.read("package.json")?.and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    };
    let base_pkg =
        js.read("package.json", When::Base)?.and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(pkg);
    for entry in js.entries(&base_pkg) {
        let was = js.exports_of(&entry, When::Base, &mut HashSet::new())?;
        let now = js.exports_of(&entry, When::Now, &mut HashSet::new())?;
        let now_map: HashMap<&str, &Export> = now.iter().map(|(k, v)| (k.as_str(), v)).collect();
        let was_map: HashMap<&str, &Export> = was.iter().map(|(k, v)| (k.as_str(), v)).collect();
        for (name, info) in &was {
            if tests.contains(&info.file) {
                continue;
            }
            match now_map.get(name.as_str()) {
                None => found.push(call.at_file(
                    &info.file,
                    format!(
                        "{name} was exported by the package entry {entry} and is gone: keep it exported as a /** @deprecated Use <new name> */ alias; {MAJOR}"
                    ),
                )),
                Some(cur) => {
                    let renamed = cur.of.as_deref().is_some_and(|o| now_map.contains_key(o));
                    let was_alias = info.of.as_deref().is_some_and(|o| was_map.contains_key(o));
                    let documented = [cur.at, cur.spec].into_iter().flatten().try_fold(false, |doc, at| {
                        Ok::<bool, ExtError>(doc || js.deprecated_doc(&cur.file, at)?)
                    })?;
                    if renamed && !was_alias && !documented {
                        found.push(call.at_line(
                            &cur.file,
                            line_no(cur.line),
                            format!(
                                "{name} is now an alias of another export: mark it /** @deprecated Use <new name> */ so its users see the rename"
                            ),
                        ));
                    }
                }
            }
        }
    }
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// `path.normalize` for a relative path: `.` and `..` resolved, `./` dropped.
fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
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

/// Which version of a file is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    /// As it is now.
    Now,
    /// As it was at the base.
    Base,
}

/// One exported name: where it is, its offsets (the declaration, the specifier in braces), and the local name it
/// aliases (`export const old = renamed`, `export { renamed as old }`).
#[derive(Debug, Clone)]
struct Export {
    file: String,
    /// Its line, from 0.
    line: usize,
    at: Option<usize>,
    spec: Option<usize>,
    of: Option<String>,
}

/// The package's modules, now and at the base.
struct Js<'c> {
    call: &'c Call<'c>,
}

impl Js<'_> {
    fn exists(&self, p: &str) -> bool {
        self.call.unit().is_file(p)
    }

    fn read(&self, p: &str, when: When) -> Result<Option<String>, ExtError> {
        match when {
            When::Now => self.call.read(p),
            When::Base => self.call.before(p),
        }
    }

    /// The source files of the package's entry points.
    fn entries(&self, pkg: &Value) -> Vec<String> {
        fn walk(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) => out.push(s.clone()),
                Value::Object(m) => m.iter().filter(|(k, _)| *k != "./package.json").for_each(|(_, x)| walk(x, out)),
                Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                _ => {}
            }
        }
        let mut targets = Vec::new();
        for k in ["exports", "source", "main", "module", "types", "typings"] {
            if let Some(e) = pkg.get(k) {
                walk(e, &mut targets);
            }
        }
        let mut out: Vec<String> = Vec::new();
        for t in targets.iter().filter(|t| !t.contains('*')) {
            let p = normalize(t);
            let p = p.strip_prefix("./").unwrap_or(&p);
            let stem = regex!(r"\.d\.[cm]?ts$|\.[cm]?[jt]sx?$").replace(p, "").into_owned();
            let build = regex!(r"^(dist|lib|build|out|esm|cjs|es|types)/");
            let mut stems: Vec<String> = Vec::new();
            for s in [stem.clone(), build.replace(&stem, "src/").into_owned(), build.replace(&stem, "").into_owned()] {
                if !stems.contains(&s) {
                    stems.push(s);
                }
            }
            for s in stems {
                for ext in SOURCE {
                    let c = format!("{s}{ext}");
                    if self.exists(&c) && !regex!(r"\.d\.[cm]?ts$").is_match(&c) && !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
        out
    }

    /// The module a relative specifier of `from` names.
    fn resolve(&self, from: &str, spec: &str) -> Option<String> {
        if !spec.starts_with('.') {
            return None;
        }
        let dir = dir_of(from);
        let joined = if dir.is_empty() { spec.to_owned() } else { format!("{dir}/{spec}") };
        let base = regex!(r"\.[cm]?jsx?$").replace(&normalize(&joined), "").into_owned();
        SOURCE
            .iter()
            .map(|e| format!("{base}{e}"))
            .chain(SOURCE.iter().map(|e| normalize(&format!("{base}/index{e}"))))
            .find(|c| self.exists(c) || self.call.is_changed(c))
    }

    /// The exports of a module (`export *` followed through relative modules).
    fn exports_of(
        &self,
        file: &str,
        when: When,
        seen: &mut HashSet<String>,
    ) -> Result<Vec<(String, Export)>, ExtError> {
        let mut out: Vec<(String, Export)> = Vec::new();
        if !seen.insert(file.to_owned()) {
            return Ok(out);
        }
        let Some(raw) = self.read(file, when)? else {
            return Ok(out);
        };
        let text = strip_comments(&raw);
        let has = |out: &Vec<(String, Export)>, n: &str| out.iter().any(|(k, _)| k == n);
        let export = |line: usize, at: Option<usize>, spec: Option<usize>, of: Option<String>| Export {
            file: file.to_owned(),
            line,
            at,
            spec,
            of,
        };
        let decl = regex!(
            r"\bexport\s+(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(?:function\*?|class|const|let|var|enum|interface|type|namespace)\s+([A-Za-z_$][\w$]*)"
        );
        for m in decl.captures_iter(&text) {
            let (Some(whole), Some(name)) = (m.get(0), m.get(1)) else {
                continue;
            };
            let name = name.as_str().to_owned();
            if has(&out, &name) {
                continue;
            }
            let rest = text[whole.end()..].split('\n').next().unwrap_or("");
            let of = if regex!(r"\b(const|let|var)\s+[\w$]+$").is_match(whole.as_str()) {
                regex!(r"^\s*(?::[^=]+)?=\s*([A-Za-z_$][\w$]*)\s*;?\s*$").captures(rest).map(|c| c[1].to_owned())
            } else {
                None
            };
            out.push((name, export(line_at(&text, whole.start()), Some(whole.start()), None, of)));
        }
        for m in regex!(r"\bexport\s+default\b").find_iter(&text) {
            if !has(&out, "default") {
                out.push(("default".into(), export(line_at(&text, m.start()), None, None, None)));
            }
        }
        for m in regex!(r#"\bexport\s+(?:type\s+)?\{([^}]*)\}(?:\s*from\s*["']([^"']+)["'])?"#).captures_iter(&text) {
            let (Some(whole), Some(list)) = (m.get(0), m.get(1)) else {
                continue;
            };
            let mut off = list.start();
            for part in list.as_str().split(',') {
                let spec = off + part.len() - part.trim_start().len();
                off += part.len() + 1;
                let p = regex!(r"^type\s+").replace(part.trim(), "");
                if p.is_empty() {
                    continue;
                }
                let mut it = regex!(r"\s+as\s+").splitn(&p, 2);
                let local = it.next().unwrap_or("").trim().to_owned();
                let name = it.next().map_or_else(|| local.clone(), |x| x.trim().to_owned());
                if !has(&out, &name) {
                    let of = (local != name && name != "default").then(|| local.clone());
                    out.push((name, export(line_at(&text, whole.start()), Some(whole.start()), Some(spec), of)));
                }
            }
        }
        for m in regex!(r"\bexport\s+\*\s+as\s+([A-Za-z_$][\w$]*)\s+from").captures_iter(&text) {
            let (Some(whole), Some(name)) = (m.get(0), m.get(1)) else {
                continue;
            };
            if !has(&out, name.as_str()) {
                out.push((name.as_str().to_owned(), export(line_at(&text, whole.start()), None, None, None)));
            }
        }
        for m in regex!(r#"\bexport\s+\*\s+from\s*["']([^"']+)["']"#).captures_iter(&text) {
            let Some(target) = self.resolve(file, &m[1]) else {
                continue;
            };
            for (name, info) in self.exports_of(&target, when, seen)? {
                if name != "default" && !has(&out, &name) {
                    out.push((name, info));
                }
            }
        }
        Ok(out)
    }

    /// Whether a JSDoc block right before offset `at` of `file` (now) has `@deprecated`.
    fn deprecated_doc(&self, file: &str, at: usize) -> Result<bool, ExtError> {
        let raw = self.call.read(file)?.unwrap_or_default();
        let mut at = at.min(raw.len());
        while at > 0 && !raw.is_char_boundary(at) {
            at -= 1;
        }
        let before = raw[..at].trim_end();
        Ok(before.ends_with("*/")
            && before.rfind("/**").is_some_and(|open| regex!(r"@deprecated\b").is_match(&before[open..])))
    }
}

/// The line (from 0) of a byte offset.
fn line_at(text: &str, index: usize) -> usize {
    text[..index].matches('\n').count()
}

/// The text with its comments blanked, offsets kept.
fn strip_comments(t: &str) -> String {
    let blank = |m: &str| -> String {
        m.chars().map(|c| if c == '\n' { "\n".to_owned() } else { " ".repeat(c.len_utf8()) }).collect()
    };
    let s = regex!(r"(?s)/\*.*?\*/").replace_all(t, |c: &regex::Captures<'_>| blank(&c[0]));
    regex!(r#"(^|[^:"'`\\])(//[^\n]*)"#)
        .replace_all(&s, |c: &regex::Captures<'_>| format!("{}{}", &c[1], blank(&c[2])))
        .into_owned()
}

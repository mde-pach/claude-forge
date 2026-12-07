//! `public-api-ts` (pack `typescript/library`): names exported by the package's entry points (`package.json`
//! `exports`, `main`, `module`, `types`, mapped from a build directory to `src/`; `export *` followed through
//! relative modules) in the base are still exported, and a name that became an alias of another export carries a
//! `/** @deprecated */` JSDoc comment. The code compares with the base itself.

use std::collections::{HashMap, HashSet};

use forge_sdk::action::{ActionResponse, Attribution};
use serde_json::Value;

use crate::support::text::{dir_of, line_no};
use crate::support::{Answer, Call, ExtError, regex};

/// The role of test files: no package's API.
const TEST_FILES: &str = "test-files";

/// What the person may do about a removal.
const MAJOR: &str = "if the removal is intended for a major version, ask the user to accept this change";

/// The source extensions an entry point's stem is completed with, in order.
const SOURCE: &[&str] = &[".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".jsx"];

pub(crate) fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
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
        for (name, info) in was.iter().filter(|(_, info)| !tests.contains(&info.file)) {
            let Some(cur) = now_map.get(name.as_str()) else {
                found.push(call.at_file(
                    &info.file,
                    format!(
                        "{name} was exported by the package entry {entry} and is gone: keep it exported as a /** @deprecated Use <new name> */ alias; {MAJOR}"
                    ),
                ));
                continue;
            };
            if cur.aliases(&now_map) && !info.aliases(&was_map) && !js.documented(cur)? {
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
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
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

impl Export {
    /// Whether it is an alias of another of `exports`.
    fn aliases(&self, exports: &HashMap<&str, &Export>) -> bool {
        self.of.as_deref().is_some_and(|o| exports.contains_key(o))
    }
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
        for e in ["exports", "source", "main", "module", "types", "typings"].iter().filter_map(|k| pkg.get(k)) {
            walk(e, &mut targets);
        }
        let paths = targets.iter().filter(|t| !t.contains('*')).filter_map(|t| forge_core::relpath::normalize_rel(t));
        let mut out: Vec<String> = Vec::new();
        for c in paths.flat_map(|p| sources_of(p.as_str())) {
            if self.exists(&c) && !out.contains(&c) {
                out.push(c);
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
        let base = regex!(r"\.[cm]?jsx?$").replace(&forge_core::relpath::normalize_rel(&joined)?, "").into_owned();
        SOURCE
            .iter()
            .map(|e| format!("{base}{e}"))
            .chain(SOURCE.iter().map(|e| format!("{base}/index{e}").trim_start_matches('/').to_owned()))
            .find(|c| self.exists(c) || self.call.is_changed(c))
    }

    /// The exports of a module (`export *` followed through relative modules).
    fn exports_of(
        &self,
        file: &str,
        when: When,
        seen: &mut HashSet<String>,
    ) -> Result<Vec<(String, Export)>, ExtError> {
        if !seen.insert(file.to_owned()) {
            return Ok(Vec::new());
        }
        let Some(raw) = self.read(file, when)? else {
            return Ok(Vec::new());
        };
        let module = Module { file, text: strip_comments(&raw) };
        let mut out: Vec<(String, Export)> = Vec::new();
        let own = [module.declared(), module.defaults(), module.listed(), module.namespaces()];
        for (name, e) in own.into_iter().flatten() {
            add(&mut out, name, e);
        }
        for m in regex!(r#"\bexport\s+\*\s+from\s*["']([^"']+)["']"#).captures_iter(&module.text) {
            let Some(target) = self.resolve(file, &m[1]) else {
                continue;
            };
            for (name, info) in self.exports_of(&target, when, seen)?.into_iter().filter(|(n, _)| n != "default") {
                add(&mut out, name, info);
            }
        }
        Ok(out)
    }

    /// Whether a JSDoc block right before its declaration or its specifier (now) has `@deprecated`.
    fn documented(&self, e: &Export) -> Result<bool, ExtError> {
        for at in [e.at, e.spec].into_iter().flatten() {
            if self.deprecated_doc(&e.file, at)? {
                return Ok(true);
            }
        }
        Ok(false)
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

/// Adds an export unless its name is there already.
fn add(out: &mut Vec<(String, Export)>, name: String, e: Export) {
    if !out.iter().any(|(k, _)| *k == name) {
        out.push((name, e));
    }
}

/// The source files an entry point's built file `p` may come from: its stem as it is, mapped from a build
/// directory to `src/`, or to the top, with each source extension (declaration files left out).
fn sources_of(p: &str) -> Vec<String> {
    let stem = regex!(r"\.d\.[cm]?ts$|\.[cm]?[jt]sx?$").replace(p, "").into_owned();
    let build = regex!(r"^(dist|lib|build|out|esm|cjs|es|types)/");
    let stems = [build.replace(&stem, "src/").into_owned(), build.replace(&stem, "").into_owned()];
    std::iter::once(stem)
        .chain(stems)
        .flat_map(|s| SOURCE.iter().map(move |ext| format!("{s}{ext}")))
        .filter(|c| !regex!(r"\.d\.[cm]?ts$").is_match(c))
        .collect()
}

/// A module's text, comments blanked, to read its exports from; each form of export is one method, in the order
/// they are added.
struct Module<'f> {
    file: &'f str,
    text: String,
}

impl Module<'_> {
    fn export(&self, offset: usize, at: Option<usize>, spec: Option<usize>, of: Option<String>) -> Export {
        Export { file: self.file.to_owned(), line: line_at(&self.text, offset), at, spec, of }
    }

    /// `export function f`, `export const a = b` (an alias of `b`), …
    fn declared(&self) -> Vec<(String, Export)> {
        let decl = regex!(
            r"\bexport\s+(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(?:function\*?|class|const|let|var|enum|interface|type|namespace)\s+([A-Za-z_$][\w$]*)"
        );
        decl.captures_iter(&self.text)
            .filter_map(|m| {
                let (whole, name) = (m.get(0)?, m.get(1)?);
                let rest = self.text[whole.end()..].split('\n').next().unwrap_or("");
                let of = regex!(r"\b(const|let|var)\s+[\w$]+$")
                    .is_match(whole.as_str())
                    .then(|| regex!(r"^\s*(?::[^=]+)?=\s*([A-Za-z_$][\w$]*)\s*;?\s*$").captures(rest))
                    .flatten()
                    .map(|c| c[1].to_owned());
                Some((name.as_str().to_owned(), self.export(whole.start(), Some(whole.start()), None, of)))
            })
            .collect()
    }

    /// `export default`.
    fn defaults(&self) -> Vec<(String, Export)> {
        let found = regex!(r"\bexport\s+default\b").find_iter(&self.text);
        found.map(|m| ("default".into(), self.export(m.start(), None, None, None))).collect()
    }

    /// `export { a, b as c }`, with or without `from`.
    fn listed(&self) -> Vec<(String, Export)> {
        let mut out = Vec::new();
        for m in
            regex!(r#"\bexport\s+(?:type\s+)?\{([^}]*)\}(?:\s*from\s*["']([^"']+)["'])?"#).captures_iter(&self.text)
        {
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
                let of = (local != name && name != "default").then_some(local);
                out.push((name, self.export(whole.start(), Some(whole.start()), Some(spec), of)));
            }
        }
        out
    }

    /// `export * as ns from`.
    fn namespaces(&self) -> Vec<(String, Export)> {
        regex!(r"\bexport\s+\*\s+as\s+([A-Za-z_$][\w$]*)\s+from")
            .captures_iter(&self.text)
            .filter_map(|m| Some((m.get(1)?.as_str().to_owned(), self.export(m.get(0)?.start(), None, None, None))))
            .collect()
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

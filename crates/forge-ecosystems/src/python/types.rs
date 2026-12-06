//! The python pack's `type-service` code `ty` (spec 06, "The type service"; resolution 116): what it asks
//! `ty server`, started through the SDK's language clients as the tool's `serve.types` entry says. Its own: ty's
//! settings (the project's environment), each expression bound to a fresh name to ask its type, the type hierarchy,
//! a declaration's package and module from its file (site-packages, the standard library, typeshed, `-stubs`),
//! `typing.Any` and ty's own Unknown, and Python's import statements.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use forge_sdk::Ports;
use forge_sdk::types::{
    Ask, ConfigureInput, Configured, Decl, DiagFile, Diagnostic, FileDiagnostics, Findings, Found, Known,
    LanguageClients, LanguageConnection, Match, ServerError, ServerLaunch, TypeServer, TypeServiceCode,
};
use serde_json::{Map, Value, json};

use crate::lsp::{
    Loc, Pos, as_array, diagnostic, index_of, last_word, next_word, path_of, position, read_text, same_file, uri,
};

/// The `type-service` code `ty`.
pub(crate) const TY: TypeServiceCode = TypeServiceCode { start, configure };

/// ty's settings (answered to its `workspace/configuration` as `{settings}`): the project's environment as the
/// active one, when it has one.
fn configure(input: &ConfigureInput<'_>, _: &Ports<'_>) -> Configured {
    let mut ty = Map::new();
    if let Some(env) = input.environment {
        ty.insert(
            "pythonExtension".into(),
            json!({"activeEnvironment": {"executable": {"uri": uri(&env.exe), "sysPrefix": env.prefix}}}),
        );
    }
    let settings = if ty.is_empty() { Value::Null } else { Value::Object(ty) };
    Configured { settings, failures: Vec::new() }
}

fn start(
    launch: &ServerLaunch,
    clients: &dyn LanguageClients,
    _: &Ports<'_>,
) -> Result<Box<dyn TypeServer>, ServerError> {
    let root = std::fs::canonicalize(&launch.root).unwrap_or_else(|_| launch.root.clone());
    let lsp = clients.start(launch)?;
    Ok(Box::new(Python { root, lsp, texts: HashMap::new(), cache: HashMap::new() }))
}

fn failed(e: impl std::fmt::Display) -> ServerError {
    ServerError::Failed(e.to_string())
}

type Item = (usize, String, usize, usize);

/// One `ty server` and what it was shown.
struct Python {
    root: PathBuf,
    lsp: Box<dyn LanguageConnection>,
    texts: HashMap<PathBuf, String>,
    cache: HashMap<Loc, HashSet<Decl>>,
}

/// The syntax errors of a diagnostic report.
fn syntax_count(report: &Value) -> usize {
    as_array(&report["items"])
        .iter()
        .filter(|d| d.get("code").and_then(Value::as_str) == Some("invalid-syntax"))
        .count()
}

fn locations(r: &Value) -> Vec<(Loc, Value)> {
    as_array(r)
        .into_iter()
        .filter_map(|l| {
            let u = l.get("targetUri").or_else(|| l.get("uri"))?.as_str()?.to_owned();
            let rg = l.get("targetSelectionRange").or_else(|| l.get("targetRange")).or_else(|| l.get("range"))?;
            let pos = Pos::from_json(&rg["start"])?;
            let whole = l.get("targetRange").or_else(|| l.get("range")).cloned().unwrap_or(Value::Null);
            Some((Loc { uri: u, pos }, whole))
        })
        .collect()
}

impl Python {
    /// The file as it is on disk, shown when it differs from what the server has.
    fn sync(&mut self, path: &Path) -> Result<String, ServerError> {
        let text = read_text(path).ok_or_else(|| failed(format!("cannot read {}", path.display())))?;
        if self.texts.get(path) != Some(&text) {
            self.lsp.show(path, &text);
            self.texts.insert(path.to_path_buf(), text.clone());
        }
        Ok(text)
    }

    fn syntax_errors(&self, path: &Path) -> Result<usize, ServerError> {
        Ok(syntax_count(&self.lsp.diagnostics(path).wait()?))
    }

    /// (package, module) of a declaration file.
    fn declared_in(&self, path: &Path) -> (Option<String>, Option<String>) {
        let p = path.to_string_lossy().replace('\\', "/");
        let mut rel: Option<String> = None;
        for marker in ["/site-packages/", "/dist-packages/"] {
            if let Some(i) = p.rfind(marker) {
                rel = Some(p[i + marker.len()..].to_owned());
                break;
            }
        }
        if rel.is_none() {
            // the standard library's own sources: lib/python3.X/
            let mut from = 0;
            while let Some(i) = p[from..].find("/lib/python3.") {
                let at = from + i + "/lib/python3.".len();
                let digits = p[at..].bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 && p[at + digits..].starts_with('/') {
                    rel = Some(p[at + digits + 1..].to_owned());
                }
                from = at;
            }
        }
        if rel.is_none()
            && let Some(i) = p.rfind("/typeshed/")
        {
            let rest: Vec<&str> = p[i + "/typeshed/".len()..].split('/').collect();
            if let Some(s) = rest.iter().position(|s| *s == "stdlib") {
                rel = Some(rest[s + 1..].join("/"));
            } else if let Some(s) = rest.iter().position(|s| *s == "stubs") {
                rel = Some(rest.get(s + 2..).unwrap_or_default().join("/"));
            }
        }
        let mut project = false;
        let rel = match rel {
            Some(r) => r,
            None => {
                let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                let Ok(r) = real.strip_prefix(&self.root) else {
                    return (None, None);
                };
                project = true;
                let r = r.to_string_lossy().into_owned();
                r.strip_prefix("src/").map(str::to_owned).unwrap_or(r)
            }
        };
        let rel = rel.strip_suffix(".pyi").or_else(|| rel.strip_suffix(".py")).unwrap_or(&rel);
        let mut segs: Vec<String> = rel.split('/').filter(|s| !s.is_empty()).map(str::to_owned).collect();
        if segs.last().map(String::as_str) == Some("__init__") {
            segs.pop();
        }
        if segs.is_empty() {
            return (None, None);
        }
        if let Some(s) = segs[0].strip_suffix("-stubs") {
            segs[0] = s.to_owned();
        }
        let module = segs.join(".");
        ((!project).then(|| segs[0].clone()), Some(module))
    }

    /// The declarations of the type declared at `loc` and of its supertypes (the server's type hierarchy), at
    /// most 64.
    fn hierarchy(&mut self, loc: &Loc) -> Result<HashSet<Decl>, ServerError> {
        if let Some(c) = self.cache.get(loc) {
            return Ok(c.clone());
        }
        let mut out = HashSet::new();
        let mut seen = HashSet::new();
        let items = self
            .lsp
            .request(
                "textDocument/prepareTypeHierarchy",
                json!({"textDocument": {"uri": loc.uri}, "position": loc.pos.json()}),
            )
            .wait()?;
        let items = as_array(&items);
        let file = path_of(&loc.uri);
        if items.is_empty() {
            let (package, module) = self.declared_in(&file);
            out.insert(Decl { package, module, name: word_at(&file, loc.pos, None) });
        }
        let mut todo = items;
        while let Some(item) = todo.pop() {
            if seen.len() >= 64 {
                break;
            }
            let key = (item["uri"].as_str().unwrap_or("").to_owned(), item["selectionRange"]["start"].to_string());
            if !seen.insert(key) {
                continue;
            }
            let (package, module) = self.declared_in(&path_of(item["uri"].as_str().unwrap_or("")));
            out.insert(Decl { package, module, name: item["name"].as_str().map(str::to_owned) });
            let sup = self.lsp.request("typeHierarchy/supertypes", json!({"item": item})).wait()?;
            todo.extend(as_array(&sup));
        }
        let outside = std::fs::canonicalize(&file).map(|f| !f.starts_with(&self.root)).unwrap_or(true);
        if outside || loc.uri.contains("/site-packages/") {
            self.cache.insert(loc.clone(), out.clone());
        }
        Ok(out)
    }

    /// What was found for the types (`wanted`) and the declared names (`named`) of one file: each expression is
    /// bound to a fresh name, in memory only, and the type definition of that name is asked; then the file is
    /// shown as it is.
    fn check_file(&mut self, path: &Path, wanted: &[Item], named: &[Item]) -> Result<Findings, ServerError> {
        let text = self.sync(path)?;
        let mut found = if named.is_empty() { HashMap::new() } else { self.declared(path, &text, named)? };
        if wanted.is_empty() {
            return Ok(found);
        }
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        let slot: Vec<usize> = wanted
            .iter()
            .map(|&(_, _, s, e)| {
                let r = (s.min(text.len()), e.min(text.len()));
                ranges.iter().position(|x| *x == r).unwrap_or_else(|| {
                    ranges.push(r);
                    ranges.len() - 1
                })
            })
            .collect();
        let mut unchecked: HashSet<usize> = HashSet::new();
        let mut base_errors: Option<usize> = None;
        let results = loop {
            let active: Vec<usize> = (0..ranges.len()).filter(|n| !unchecked.contains(n)).collect();
            let (overlay, anchors) = bind(&text, &ranges, &active);
            self.lsp.show(path, &overlay);
            // code that is not an expression (a parameter's or a keyword argument's name) makes the binding
            // unparsable: its type cannot be asked (asked with the types, in one go)
            let syntax = self.lsp.diagnostics(path);
            let waits: Vec<_> = active
                .iter()
                .map(|n| {
                    let at = position(&overlay, anchors[n]).json();
                    let params = json!({"textDocument": {"uri": uri(path)}, "position": at});
                    (*n, self.lsp.request("textDocument/typeDefinition", params))
                })
                .collect();
            let errors = syntax_count(&syntax.wait()?);
            let mut results: HashMap<usize, Vec<Loc>> = HashMap::new();
            for (n, w) in waits {
                results.insert(n, locations(&w.wait()?).into_iter().map(|l| l.0).collect());
            }
            if errors == 0 {
                break results;
            }
            let base = match base_errors {
                Some(b) => b,
                None => {
                    self.lsp.show(path, &text);
                    let b = self.syntax_errors(path)?;
                    base_errors = Some(b);
                    b
                }
            };
            let mut more = false;
            if errors > base {
                for &n in &active {
                    let (one, _) = bind(&text, &ranges, &[n]);
                    self.lsp.show(path, &one);
                    if self.syntax_errors(path)? > base {
                        unchecked.insert(n);
                        more = true;
                    }
                }
            }
            if !more {
                // the errors are not one binding's: answer with what was found
                self.lsp.show(path, &overlay);
                break results;
            }
        };
        self.lsp.show(path, &text);
        let mut per_range = Vec::new();
        for n in 0..ranges.len() {
            if unchecked.contains(&n) {
                per_range.push(Found::Unchecked);
                continue;
            }
            let mut decls = HashSet::new();
            for l in results.get(&n).cloned().unwrap_or_default() {
                decls.extend(self.hierarchy(&l)?);
            }
            // Any and Unknown (an unannotated parameter, an unresolved import) say nothing
            let unknown = decls.iter().all(|d| {
                (d.package.as_deref() == Some("typing") && d.name.as_deref() == Some("Any"))
                    || d.module.as_deref().unwrap_or("").starts_with("ty_extensions")
            });
            let mut decls: Vec<Decl> = decls.into_iter().collect();
            decls.sort();
            let known = if unknown { Known::Unknown } else { Known::Known };
            per_range.push(Found::Decls { decls, known });
        }
        for (i, w) in wanted.iter().enumerate() {
            found.insert((w.0, w.1.clone()), per_range[slot[i]].clone());
        }
        Ok(found)
    }

    /// The declarations the definition of each expression's last name gives.
    fn declared(&mut self, path: &Path, text: &str, named: &[Item]) -> Result<Findings, ServerError> {
        let mut out = HashMap::new();
        let mut asked = Vec::new();
        let mut at_of: Vec<((usize, String), usize)> = Vec::new();
        for (n, var, s, e) in named {
            let expr = text.get(*s..*e).unwrap_or("");
            let name = last_word(expr, false).filter(|(i, _)| *i == 0 || expr[..*i].trim_end().ends_with('.'));
            let Some((i, _)) = name else {
                out.insert((*n, var.clone()), Found::Decls { decls: vec![], known: Known::Unknown });
                continue;
            };
            let at = s + i;
            if !asked.iter().any(|a: &(usize, _)| a.0 == at) {
                let params = json!({"textDocument": {"uri": uri(path)}, "position": position(text, at).json()});
                asked.push((at, self.lsp.request("textDocument/definition", params)));
            }
            at_of.push(((*n, var.clone()), at));
        }
        let mut answers: HashMap<usize, Found> = HashMap::new();
        for (at, wait) in asked {
            let mut decls = HashSet::new();
            for (l, whole) in locations(&wait.wait()?) {
                let f = path_of(&l.uri);
                let body = if same_file(&f, path) { Some(text.to_owned()) } else { read_text(&f) };
                let Some(body) = body else { continue };
                if in_import(&body, index_of(&body, l.pos)) {
                    continue; // the server stopped at an import it could not resolve
                }
                let (package, module) = self.declared_in(&f);
                let zero = json!({"line": 0, "character": 0});
                if whole["start"] == zero && whole["end"] == zero {
                    // a module: declared by its file, with its name
                    let name = module
                        .as_deref()
                        .and_then(|m| m.rsplit('.').next())
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    decls.insert(Decl { package, module, name });
                } else {
                    decls.insert(Decl { package, module, name: word_at(&f, l.pos, Some(&body)) });
                }
            }
            let mut decls: Vec<Decl> = decls.into_iter().collect();
            decls.sort();
            let known = if decls.is_empty() { Known::Unknown } else { Known::Known };
            answers.insert(at, Found::Decls { decls, known });
        }
        for (k, at) in at_of {
            if let Some(a) = answers.get(&at) {
                out.insert(k, a.clone());
            }
        }
        Ok(out)
    }
}

impl TypeServer for Python {
    fn describe(&self) -> String {
        self.lsp.describe()
    }

    fn alive(&self) -> bool {
        self.lsp.alive()
    }

    fn stop(&mut self) {
        self.lsp.stop();
    }

    fn changed(&mut self, path: &Path) {
        if self.lsp.is_open(path) {
            if path.exists() {
                let _ = self.sync(path);
            }
            return;
        }
        self.lsp.changed_on_disk(path);
    }

    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError> {
        let mut by_file: Vec<(String, Vec<Item>, Vec<Item>)> = Vec::new();
        for (n, m) in matches.iter().enumerate() {
            for (var, question) in &m.questions {
                let Some(b) = m.bindings.get(var) else {
                    continue;
                };
                let i = by_file.iter().position(|f| f.0 == m.file).unwrap_or_else(|| {
                    by_file.push((m.file.clone(), Vec::new(), Vec::new()));
                    by_file.len() - 1
                });
                let item = (n, var.clone(), b.start, b.end);
                match question.asks() {
                    Ask::Declared => by_file[i].2.push(item),
                    _ => by_file[i].1.push(item),
                }
            }
        }
        let mut found = HashMap::new();
        for (file, wanted, named) in by_file {
            let path = self.root.join(&file);
            found.extend(self.check_file(&path, &wanted, &named)?);
        }
        Ok(found)
    }

    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        let mut out = Vec::new();
        for f in files {
            let path = self.root.join(&f.path);
            let Some(now) = read_text(&path) else {
                out.push(FileDiagnostics { path: f.path.clone(), now: vec![], base: vec![] });
                continue;
            };
            let of = |lsp: &mut Box<dyn LanguageConnection>, text: &str| -> Result<Vec<Diagnostic>, ServerError> {
                lsp.show(&path, text);
                let report = lsp.diagnostics(&path).wait()?;
                Ok(as_array(&report["items"]).iter().map(|d| diagnostic(&f.path, d)).collect())
            };
            let base = match f.base.as_ref().and_then(|b| read_text(b)) {
                Some(b) => of(&mut self.lsp, &b)?,
                None => vec![],
            };
            let now_d = of(&mut self.lsp, &now)?;
            self.texts.insert(path.clone(), now);
            out.push(FileDiagnostics { path: f.path.clone(), now: now_d, base });
        }
        Ok(out)
    }

    fn check(&mut self, _: &[DiagFile]) -> Result<Vec<Diagnostic>, ServerError> {
        Err(ServerError::Declined("checks Python through ty, not the server".to_owned()))
    }

    fn module_separator(&self) -> char {
        '.'
    }

    fn preload(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn warm(&mut self, file: &Path) {
        let _ = self.sync(file);
    }
}

/// The text with the expressions of `ranges[n]` (n in `which`) each bound to a fresh name
/// (`(__forge_t<n> := (<expr>))`), and {n: offset inside that name}.
fn bind(text: &str, ranges: &[(usize, usize)], which: &[usize]) -> (String, HashMap<usize, usize>) {
    // at each start the opening, at each end the closing; at the same offset closings first (inner first), then
    // openings (outer first)
    let mut events: Vec<(usize, u8, i64, usize, String)> = Vec::new();
    for &n in which {
        let (s, e) = ranges[n];
        let size = i64::try_from(e - s).unwrap_or(i64::MAX);
        events.push((s, 1, -size, n, format!("(__forge_t{n} := (")));
        events.push((e, 0, size, n, "))".to_owned()));
    }
    events.sort();
    let mut out = String::with_capacity(text.len() + events.len() * 16);
    let mut last = 0;
    let mut anchors = HashMap::new();
    for (off, kind, _, n, piece) in events {
        out.push_str(&text[last..off]);
        last = off;
        if kind == 1 {
            anchors.insert(n, out.len() + 3);
        }
        out.push_str(&piece);
    }
    out.push_str(&text[last..]);
    (out, anchors)
}

/// The declared name at `pos` (`class`, `def`, `type`, `async` skipped).
fn word_at(path: &Path, pos: Pos, text: Option<&str>) -> Option<String> {
    let owned;
    let text = match text {
        Some(t) => t,
        None => {
            owned = read_text(path)?;
            &owned
        }
    };
    let mut i = index_of(text, pos);
    loop {
        let (at, w) = next_word(text, i, false)?;
        if !["class", "def", "type", "async"].contains(&w) {
            return Some(w.to_owned());
        }
        i = at + w.len();
    }
}

/// Whether byte offset `index` is inside an import statement of the Python source `text`.
fn in_import(text: &str, index: usize) -> bool {
    import_spans(text).iter().any(|&(a, b)| a <= index && index < b)
}

/// The byte spans of the import statements of a Python source (`import …`, `from … import …`), continuation
/// lines included.
fn import_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut line_start = 0;
    while line_start < b.len() {
        let mut i = line_start;
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        let rest = &text[i..];
        let is_import = ["import", "from"]
            .iter()
            .any(|k| rest.starts_with(k) && rest[k.len()..].starts_with([' ', '\t', '\\', '(']));
        // the end of the logical line
        let mut depth = 0i32;
        let mut j = i;
        while j < b.len() {
            match b[j] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b'#' => {
                    while j < b.len() && b[j] != b'\n' {
                        j += 1;
                    }
                    continue;
                }
                b'\\' if b.get(j + 1) == Some(&b'\n') => j += 1,
                b'\'' | b'"' => {
                    let q = b[j];
                    j += 1;
                    while j < b.len() && b[j] != q && b[j] != b'\n' {
                        if b[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                }
                b';' if depth <= 0 && is_import => break,
                b'\n' if depth <= 0 => break,
                _ => {}
            }
            j += 1;
        }
        if is_import {
            out.push((i, j.min(b.len())));
        }
        line_start = j + 1;
    }
    out
}

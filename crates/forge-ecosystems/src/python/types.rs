//! The python pack's `type-service` code `ty` (spec 06, "The type service"; resolution 116): what it asks
//! `ty server`, started through the SDK's language clients as the tool's `serve.types` entry says. Its own: ty's
//! settings (the project's environment), each expression bound to a fresh name to ask its type, the type hierarchy,
//! a declaration's package and module from its file (site-packages, the standard library, typeshed, `-stubs`),
//! `typing.Any` and ty's own Unknown, and Python's import statements.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use forge_core::file_uri::{path_of, uri};
use forge_sdk::Ports;
use forge_sdk::types::{
    ConfigureInput, Configured, Decl, Findings, Found, Known, LanguageClients, ServerError, ServerLaunch, TypeServer,
    TypeServiceCode,
};
use serde_json::{Map, Value, json};

use crate::lsp::{Loc, Lsp, Pos, Protocol, as_array, index_of, next_word, position, read_text};
use crate::type_server::{Item, Language, Overlay, TypeService, overlay, push_new, slots};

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
    let syntax = |d: &Value| d.get("code").and_then(Value::as_str) == Some("invalid-syntax");
    let lsp = Lsp::start(launch, clients, syntax)?;
    Ok(Box::new(TypeService::new(&launch.root, Box::new(lsp), Python, Vec::new())))
}

/// `ty server`'s language.
struct Python;

impl Language for Python {
    type Server = Lsp;
    const SEPARATOR: char = '.';
    const DOLLAR: bool = false;
    const DEPENDENCIES: &'static str = "/site-packages/";

    fn decl(s: &TypeService<Python>, file: &Path, body: &str, loc: &Loc, module: bool) -> Decl {
        let (package, module_path) = declared_in(&s.root, file);
        let name = if module {
            // a module: declared by its file, with its name
            module_path.as_deref().and_then(|m| m.rsplit('.').next()).filter(|s| !s.is_empty()).map(str::to_owned)
        } else {
            word_at(body, loc.pos)
        };
        Decl { package, module: module_path, name }
    }

    fn in_import(text: &str, i: usize) -> bool {
        import_spans(text).iter().any(|&(a, b)| a <= i && i < b)
    }

    /// Each expression is bound to a fresh name, in memory only, and the type definition of that name is asked;
    /// then the file is shown as it is.
    fn check(
        s: &mut TypeService<Python>,
        path: &Path,
        wanted: &[Item],
        named: &[Item],
    ) -> Result<Findings, ServerError> {
        let text = s.sync(path)?;
        let mut found = if named.is_empty() { HashMap::new() } else { s.declared(path, &text, named, (&text, &[]))? };
        if wanted.is_empty() {
            return Ok(found);
        }
        let (ranges, slot) = slots(&text, wanted);
        let mut unchecked: HashSet<usize> = HashSet::new();
        let mut base_errors: Option<usize> = None;
        let syntax_errors = |s: &TypeService<Python>| Ok::<_, ServerError>(s.server.syntax_errors(path)()?.len());
        let results = loop {
            let active: Vec<usize> = (0..ranges.len()).filter(|n| !unchecked.contains(n)).collect();
            let shown = bind(&text, &ranges, |n| active.contains(&n));
            s.server.show(path, &shown.text);
            // code that is not an expression (a parameter's or a keyword argument's name) makes the binding
            // unparsable: its type cannot be asked (asked with the types, in one go)
            let syntax = s.server.syntax_errors(path);
            let waits: Vec<_> = active
                .iter()
                .filter_map(|&n| Some((n, shown.opens[n]?)))
                .map(|(n, open)| (n, s.server.locations("typeDefinition", path, position(&shown.text, open + 3))))
                .collect();
            let errors = syntax()?.len();
            let mut results: HashMap<usize, Vec<Loc>> = HashMap::new();
            for (n, w) in waits {
                results.insert(n, w()?.into_iter().map(|l| l.0).collect());
            }
            if errors == 0 {
                break results;
            }
            let base = match base_errors {
                Some(b) => b,
                None => {
                    s.server.show(path, &text);
                    let b = syntax_errors(s)?;
                    base_errors = Some(b);
                    b
                }
            };
            let mut more = false;
            if errors > base {
                for &n in &active {
                    s.server.show(path, &bind(&text, &ranges, |m| m == n).text);
                    if syntax_errors(s)? > base {
                        unchecked.insert(n);
                        more = true;
                    }
                }
            }
            if !more {
                // the errors are not one binding's: answer with what was found
                s.server.show(path, &shown.text);
                break results;
            }
        };
        s.server.show(path, &text);
        let mut per_range = Vec::new();
        for n in 0..ranges.len() {
            if unchecked.contains(&n) {
                per_range.push(Found::Unchecked);
                continue;
            }
            let mut decls = Vec::new();
            for l in results.get(&n).cloned().unwrap_or_default() {
                for d in hierarchy(s, &l)? {
                    push_new(&mut decls, d);
                }
            }
            // Any and Unknown (an unannotated parameter, an unresolved import) say nothing
            let unknown = decls.iter().all(|d| {
                (d.package.as_deref() == Some("typing") && d.name.as_deref() == Some("Any"))
                    || d.module.as_deref().unwrap_or("").starts_with("ty_extensions")
            });
            let known = if unknown { Known::Unknown } else { Known::Known };
            per_range.push(Found::Decls { decls, known });
        }
        for (i, w) in wanted.iter().enumerate() {
            found.insert((w.0, w.1.clone()), per_range[slot[i]].clone());
        }
        Ok(found)
    }
}

/// (package, module) of a declaration file.
fn declared_in(root: &Path, path: &Path) -> (Option<String>, Option<String>) {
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
            let Ok(r) = real.strip_prefix(root) else {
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

/// The declarations of the type declared at `loc` and of its supertypes (the server's type hierarchy), at most 64.
fn hierarchy(s: &mut TypeService<Python>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
    if let Some(c) = s.cached(loc) {
        return Ok(c);
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let params = json!({"textDocument": {"uri": loc.uri}, "position": loc.pos.json()});
    let items = as_array(&s.server.request("textDocument/prepareTypeHierarchy", params).wait()?);
    let file = path_of(&loc.uri);
    if items.is_empty() {
        let (package, module) = declared_in(&s.root, &file);
        push_new(&mut out, Decl { package, module, name: read_text(&file).and_then(|t| word_at(&t, loc.pos)) });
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
        let (package, module) = declared_in(&s.root, &path_of(item["uri"].as_str().unwrap_or("")));
        push_new(&mut out, Decl { package, module, name: item["name"].as_str().map(str::to_owned) });
        let sup = s.server.request("typeHierarchy/supertypes", json!({"item": item})).wait()?;
        todo.extend(as_array(&sup));
    }
    s.remember(loc, &out);
    Ok(out)
}

/// The text with the expressions of the ranges `active` takes each bound to a fresh name
/// (`(__forge_t<n> := (<expr>))`).
fn bind(text: &str, ranges: &[(usize, usize)], active: impl Fn(usize) -> bool) -> Overlay {
    overlay(text, ranges, active, |n| (format!("(__forge_t{n} := ("), "))".to_owned()))
}

/// The declared name at `pos` of `text` (`class`, `def`, `type`, `async` skipped).
fn word_at(text: &str, pos: Pos) -> Option<String> {
    let mut i = index_of(text, pos);
    loop {
        let (at, w) = next_word(text, i, false)?;
        if !["class", "def", "type", "async"].contains(&w) {
            return Some(w.to_owned());
        }
        i = at + w.len();
    }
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

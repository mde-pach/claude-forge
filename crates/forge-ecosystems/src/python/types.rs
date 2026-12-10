//! The python pack's `type-service` code `ty` (spec 06, "The type service"; resolution 116): what it asks
//! `ty server`, started through the SDK's language clients as the tool's `serve.types` entry says. Its own: ty's
//! settings (the project's environment), each expression bound to a fresh name to ask its type, the type hierarchy,
//! a declaration's package and module from its file (site-packages, the standard library, typeshed, `-stubs`),
//! `typing.Any` and ty's own Unknown, and Python's import statements ([`super::imports`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use forge_core::file_uri::{path_of, uri};
use forge_sdk::Ports;
use forge_sdk::types::{
    ConfigureInput, Configured, Decl, Findings, LanguageClients, ServerError, ServerLaunch, TypeServer, TypeServiceCode,
};
use serde_json::{Map, Value, json};

use super::imports::import_spans;
use crate::lsp::{Loc, Lsp, Pos, Protocol, as_array, index_of, next_word, position, read_text};
use crate::type_server::{Item, Language, Overlay, TypeService, overlay, push_new, slots};

/// The `type-service` code `ty`.
pub(crate) const TY: TypeServiceCode = TypeServiceCode { start, configure };

/// ty's settings (answered to its `workspace/configuration` as `{settings}`): every file's diagnostics, as
/// `ty check` gives them (its `typecheck` is served, 06.155); the project's environment as the active one, when it
/// has one (03.70), and the folders its editable installs' import hooks serve (`import_folders`, 06.152) as extra
/// search paths, as `ty check --extra-search-path` gets them.
fn configure(input: &ConfigureInput<'_>, _: &Ports<'_>) -> Configured {
    let mut ty = Map::new();
    ty.insert("diagnosticMode".into(), json!("workspace"));
    if let Some(env) = input.environment {
        ty.insert(
            "pythonExtension".into(),
            json!({"activeEnvironment": {"executable": {"uri": uri(&env.exe), "sysPrefix": env.prefix}}}),
        );
    }
    if let Some(folders) = input.provided.get("import_folders").filter(|f| !f.is_empty()) {
        ty.insert("configuration".into(), json!({"environment": {"extra-paths": folders}}));
    }
    Configured { settings: Value::Object(ty), failures: Vec::new() }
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
        let results = loop {
            let active: Vec<usize> = (0..ranges.len()).filter(|n| !unchecked.contains(n)).collect();
            let shown = bind(&text, &ranges, |n| active.contains(&n));
            let (errors, results) = ask_types(s, path, &shown, &active)?;
            if errors == 0 {
                break results;
            }
            let base = match base_errors {
                Some(b) => b,
                None => *base_errors.insert(errors_of(s, path, &text)?),
            };
            let unparsable = if errors > base {
                unparsable(s, path, &active, base, |n| bind(&text, &ranges, |m| m == n).text)?
            } else {
                Vec::new()
            };
            if unparsable.is_empty() {
                // the errors are not one binding's: answer with what was found
                s.server.show(path, &shown.text);
                break results;
            }
            unchecked.extend(unparsable);
        };
        s.server.show(path, &text);
        let types =
            (0..ranges.len()).map(|n| (!unchecked.contains(&n)).then(|| results.get(&n).cloned().unwrap_or_default()));
        found.extend(s.types_found(wanted, &slot, types.collect())?);
        Ok(found)
    }

    fn hierarchy(s: &mut TypeService<Python>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
        hierarchy(s, loc)
    }

    /// Any and Unknown (an unannotated parameter, an unresolved import) say nothing.
    fn says_nothing(d: &Decl) -> bool {
        (d.package.as_deref() == Some("typing") && d.name.as_deref() == Some("Any"))
            || d.module.as_deref().unwrap_or("").starts_with("ty_extensions")
    }
}

/// Shows `shown` and asks the type definition of each `active` binding: the syntax errors of `shown` and what each
/// binding's type is defined by. Code that is not an expression (a parameter's or a keyword argument's name) makes
/// the binding unparsable: its type cannot be asked (asked with the types, in one go).
fn ask_types(
    s: &mut TypeService<Python>,
    path: &Path,
    shown: &Overlay,
    active: &[usize],
) -> Result<(usize, HashMap<usize, Vec<Loc>>), ServerError> {
    s.server.show(path, &shown.text);
    let syntax = s.server.syntax_errors(path);
    let waits: Vec<_> = active
        .iter()
        .filter_map(|&n| Some((n, shown.opens[n]?)))
        .map(|(n, open)| (n, s.server.locations("typeDefinition", path, position(&shown.text, open + 3))))
        .collect();
    let errors = syntax()?.len();
    let mut results = HashMap::new();
    for (n, w) in waits {
        results.insert(n, w()?.into_iter().map(|l| l.0).collect());
    }
    Ok((errors, results))
}

/// The number of syntax errors of `text` shown as `path`.
fn errors_of(s: &mut TypeService<Python>, path: &Path, text: &str) -> Result<usize, ServerError> {
    s.server.show(path, text);
    Ok(s.server.syntax_errors(path)()?.len())
}

/// The `active` ranges whose binding alone (the text `alone` gives) has more syntax errors than the file's `base`.
fn unparsable(
    s: &mut TypeService<Python>,
    path: &Path,
    active: &[usize],
    base: usize,
    alone: impl Fn(usize) -> String,
) -> Result<Vec<usize>, ServerError> {
    let mut out = Vec::new();
    for &n in active {
        if errors_of(s, path, &alone(n))? > base {
            out.push(n);
        }
    }
    Ok(out)
}

/// (package, module) of a declaration file.
fn declared_in(root: &Path, path: &Path) -> (Option<String>, Option<String>) {
    module_of(root, path).map_or((None, None), |(package, module)| (package, Some(module)))
}

/// A declaration file's package (none in the project) and dotted module.
fn module_of(root: &Path, path: &Path) -> Option<(Option<String>, String)> {
    let p = path.to_string_lossy().replace('\\', "/");
    let (rel, project) = match library_rel(&p) {
        Some(rel) => (rel, false),
        None => (project_rel(root, path)?, true),
    };
    let rel = rel.strip_suffix(".pyi").or_else(|| rel.strip_suffix(".py")).unwrap_or(&rel);
    let mut segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.last() == Some(&"__init__") {
        segs.pop();
    }
    let top = segs.first()?.strip_suffix("-stubs").unwrap_or(segs[0]);
    let module = std::iter::once(top).chain(segs[1..].iter().copied()).collect::<Vec<_>>().join(".");
    Some(((!project).then(|| top.to_owned()), module))
}

/// A library file's path under its import root: site-packages, the standard library's own sources
/// (`lib/python3.X/`), typeshed's stdlib or stubs.
fn library_rel(p: &str) -> Option<String> {
    let site =
        ["/site-packages/", "/dist-packages/"].iter().find_map(|m| p.rfind(m).map(|i| p[i + m.len()..].to_owned()));
    let stdlib = || {
        let rel = |(i, m): (usize, &str)| {
            let at = i + m.len();
            let digits = p[at..].bytes().take_while(u8::is_ascii_digit).count();
            (digits > 0 && p[at + digits..].starts_with('/')).then(|| p[at + digits + 1..].to_owned())
        };
        p.match_indices("/lib/python3.").filter_map(rel).last()
    };
    site.or_else(stdlib).or_else(|| typeshed_rel(p))
}

fn typeshed_rel(p: &str) -> Option<String> {
    let i = p.rfind("/typeshed/")?;
    let rest: Vec<&str> = p[i + "/typeshed/".len()..].split('/').collect();
    if let Some(s) = rest.iter().position(|s| *s == "stdlib") {
        return Some(rest[s + 1..].join("/"));
    }
    let s = rest.iter().position(|s| *s == "stubs")?;
    Some(rest.get(s + 2..).unwrap_or_default().join("/"))
}

/// A project file's path in the repository, `src/` left out.
fn project_rel(root: &Path, path: &Path) -> Option<String> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let r = real.strip_prefix(root).ok()?.to_string_lossy().into_owned();
    Some(r.strip_prefix("src/").map(str::to_owned).unwrap_or(r))
}

/// The declarations of the type declared at `loc` and of its supertypes (the server's type hierarchy), at most 64.
fn hierarchy(s: &mut TypeService<Python>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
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
    while let Some(item) = todo.pop().filter(|_| seen.len() < 64) {
        let key = (item["uri"].as_str().unwrap_or("").to_owned(), item["selectionRange"]["start"].to_string());
        if !seen.insert(key) {
            continue;
        }
        let (package, module) = declared_in(&s.root, &path_of(item["uri"].as_str().unwrap_or("")));
        push_new(&mut out, Decl { package, module, name: item["name"].as_str().map(str::to_owned) });
        let sup = s.server.request("typeHierarchy/supertypes", json!({"item": item})).wait()?;
        todo.extend(as_array(&sup));
    }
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

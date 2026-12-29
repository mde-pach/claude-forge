//! The python pack's `type-service` code `ty` (spec 06, "The type service"): what it asks
//! `ty server`, started through the SDK's language clients as the tool's `language_server` entry says. Its own: ty's
//! settings (the project's environment), each expression bound to a fresh name to ask its type, the type hierarchy,
//! a declaration's package and module from its file (site-packages, the standard library, typeshed, `-stubs`),
//! `typing.Any` and ty's own Unknown, and Python's import statements ([`super::imports`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use forge_core::file_uri::path_of;
use forge_core::relpath::real_relative_to;
use forge_core::text::Dollar;
use forge_sdk::Ports;
use forge_sdk::lsp::{Lsp, list};
use forge_sdk::position::Pos;
use forge_sdk::types::{Decl, Findings, LanguageClients, Pattern, ServerError, ServerLaunch, TypeServer};
use serde_json::{Value, json};

use super::expressions::types_of;
use super::imports::import_spans;
use super::reach::Reach;
use crate::lsp::{Loc, Protocol, next_word};
use crate::type_server::{Item, Language, TypeService, push_new, slots};
use forge_core::fs::read_lossy;

/// The `type-service` code `ty`.
pub(crate) fn ty(
    launch: &ServerLaunch,
    clients: &dyn LanguageClients,
    _: &Ports<'_>,
) -> Result<Box<dyn TypeServer>, ServerError> {
    let lsp = Lsp::start(launch, clients)?;
    // the project's modules resolve from its folder (its `src` layout too), the repository, and the folders
    // editable installs serve; the installed distributions from the environment's interpreter
    let env = &launch.settings["ty"]["configuration"]["environment"];
    let at = |p: &str| if Path::new(p).is_absolute() { Path::new(p).to_path_buf() } else { launch.root.join(p) };
    let mut roots = vec![launch.folder.clone(), launch.folder.join("src"), launch.root.clone()];
    roots.extend(env["extra-paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(at));
    let python = env["python"].as_str().filter(|p| !p.is_empty()).map(at);
    // what its diagnostics say of a module it cannot import (the tool file's `uninstalled`, 06.82)
    let uninstalled = launch.uninstalled.clone();
    let lang = Python { reach: Reach::new(python.as_deref(), roots), uninstalled, imports: HashMap::new() };
    Ok(Box::new(TypeService::new(&launch.root, Box::new(lsp), lang, Vec::new())))
}

/// `ty server`'s language: what it keeps is which files can see which packages, and which packages it cannot import
/// (06.164), for the question being answered.
pub(super) struct Python {
    reach: Reach,
    uninstalled: Option<Pattern>,
    imports: HashMap<Vec<String>, Option<String>>,
}

/// The in-memory module the server is asked to import packages in (06.164), at the repository's root.
const IMPORT_PROBE: &str = "__forge_import_probe__.py";

impl Language for Python {
    type Server = Lsp;
    const SEPARATOR: char = '.';
    const DOLLAR: Dollar = Dollar::Sign;
    const DEPENDENCIES: &'static [&'static str] = &["/site-packages/", "/dist-packages/"];

    fn is_syntax(d: &Value) -> bool {
        d["code"] == "invalid-syntax"
    }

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

    fn asking(&mut self) {
        self.reach.asking();
        self.imports.clear();
    }

    fn reaches(&mut self, file: &Path, packages: &[String]) -> bool {
        self.reach.reaches(file, packages)
    }

    /// A module that imports each of `packages` (dotted names), shown in memory: the server says on each line it
    /// cannot import what the tool's `uninstalled` reads.
    fn unimportable(s: &mut TypeService<Python>, packages: &[String]) -> Result<Option<String>, ServerError> {
        if let Some(answer) = s.lang.imports.get(packages) {
            return Ok(answer.clone());
        }
        let Some(line) = s.lang.uninstalled.clone() else {
            return Ok(None);
        };
        let probe = s.root.join(IMPORT_PROBE);
        let text: String = packages.iter().map(|p| format!("import {p}\n")).collect();
        s.server.show(&probe, &text);
        let diagnostics = s.server.diagnostics(&probe, IMPORT_PROBE)?;
        let unresolved = |(at, package): (u32, &String)| {
            let mut there = diagnostics.iter().filter(|d| d.line == at);
            there.any(|d| line.named(&d.message, "module") == Some(package.as_str()))
        };
        let none = (1..).zip(packages).all(unresolved);
        let answer = none.then(|| {
            let cause = if s.lang.reach.has_environment() {
                "it is not installed in its environment"
            } else {
                "no environment of it was found"
            };
            format!("{} cannot be imported where Forge type-checks this code ({cause})", packages.join(", "))
        });
        s.lang.imports.insert(packages.to_vec(), answer.clone());
        Ok(answer)
    }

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
        let (mut ranges, slot) = slots(&text, wanted);
        // the grammar reads the star of `f(*g())` as the start of the call: the expression is what it unpacks
        for (a, b) in &mut ranges {
            *a = *b - text[*a..*b].trim_start_matches(|c: char| c == '*' || c.is_whitespace()).len();
        }
        let types = types_of(s, path, &text, &ranges)?;
        found.extend(s.types_found(wanted, &slot, types)?);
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
    let site = Python::DEPENDENCIES.iter().find_map(|m| p.rfind(m).map(|i| p[i + m.len()..].to_owned()));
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
    let r = real_relative_to(root, path)?;
    Some(r.strip_prefix("src/").map(str::to_owned).unwrap_or(r))
}

/// The declarations of the type declared at `loc` and of its supertypes (the server's type hierarchy), at most 64.
fn hierarchy(s: &mut TypeService<Python>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let params = json!({"textDocument": {"uri": loc.uri}, "position": loc.pos.json()});
    let items = list(&s.server.request("textDocument/prepareTypeHierarchy", params).wait()?);
    let file = path_of(&loc.uri);
    if items.is_empty() {
        let (package, module) = declared_in(&s.root, &file);
        push_new(&mut out, Decl { package, module, name: read_lossy(&file).and_then(|t| word_at(&t, loc.pos)) });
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
        todo.extend(list(&sup));
    }
    Ok(out)
}

/// The declared name at `pos` of `text` (`class`, `def`, `type`, `async` skipped).
fn word_at(text: &str, pos: Pos) -> Option<String> {
    let mut i = pos.index(text);
    loop {
        let (at, w) = next_word(text, i, Dollar::Sign)?;
        if !["class", "def", "type", "async"].contains(&w) {
            return Some(w.to_owned());
        }
        i = at + w.len();
    }
}

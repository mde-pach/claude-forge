//! The python pack's `type-service` code `ty` (spec 06, "The type service"; resolution 116): what it asks
//! `ty server`, started through the SDK's language clients as the tool's `serve.types` entry says. Its own: ty's
//! settings (the project's environment), each expression bound to a fresh name to ask its type, the type hierarchy,
//! a declaration's package and module from its file (site-packages, the standard library, typeshed, `-stubs`),
//! `typing.Any` and ty's own Unknown, and Python's import statements ([`super::imports`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use forge_core::file_uri::path_of;
use forge_sdk::Ports;
use forge_sdk::types::{Decl, Findings, LanguageClients, ServerError, ServerLaunch, TypeServer, TypeServiceCode};
use serde_json::{Value, json};

use super::imports::{import_spans, line_end};
use super::reach::Reach;
use crate::lsp::{Loc, Lsp, Pos, Protocol, as_array, index_of, next_word, position};
use crate::type_server::{Item, Language, Overlay, TypeService, overlay, push_new, slots};
use forge_core::fs::read_lossy;

/// The `type-service` code `ty`.
pub(crate) const TY: TypeServiceCode = TypeServiceCode { start };

fn start(
    launch: &ServerLaunch,
    clients: &dyn LanguageClients,
    _: &Ports<'_>,
) -> Result<Box<dyn TypeServer>, ServerError> {
    let syntax = |d: &Value| d.get("code").and_then(Value::as_str) == Some("invalid-syntax");
    let lsp = Lsp::start(launch, clients, syntax)?;
    // the project's modules resolve from its folder (its `src` layout too), the repository, and the folders
    // editable installs serve; the installed distributions from the environment's interpreter
    let env = &launch.settings["ty"]["configuration"]["environment"];
    let at = |p: &str| if Path::new(p).is_absolute() { Path::new(p).to_path_buf() } else { launch.root.join(p) };
    let mut roots = vec![launch.folder.clone(), launch.folder.join("src"), launch.root.clone()];
    roots.extend(env["extra-paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(at));
    let python = env["python"].as_str().filter(|p| !p.is_empty()).map(at);
    // what its diagnostics say of a module it cannot import (the tool file's unresolved line, 06.82)
    let unresolved = launch.unresolved.as_deref().and_then(|p| regex::Regex::new(p).ok());
    let lang = Python { reach: Reach::new(python.as_deref(), roots), unresolved, imports: HashMap::new() };
    Ok(Box::new(TypeService::new(&launch.root, Box::new(lsp), lang, Vec::new())))
}

/// `ty server`'s language: what it keeps is which files can see which packages, and which packages it cannot import
/// (06.164), for the question being answered.
struct Python {
    reach: Reach,
    unresolved: Option<regex::Regex>,
    imports: HashMap<Vec<String>, Option<String>>,
}

/// The in-memory module the server is asked to import packages in (06.164), at the repository's root.
const IMPORT_PROBE: &str = "__forge_import_probe__.py";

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

    fn asking(&mut self) {
        self.reach.asking();
        self.imports.clear();
    }

    fn reaches(&mut self, file: &Path, packages: &[String]) -> bool {
        self.reach.reaches(file, packages)
    }

    /// A module that imports each of `packages` (dotted names), shown in memory: the server says on each line it
    /// cannot import what the tool's unresolved line reads.
    fn unimportable(s: &mut TypeService<Python>, packages: &[String]) -> Result<Option<String>, ServerError> {
        if let Some(answer) = s.lang.imports.get(packages) {
            return Ok(answer.clone());
        }
        let Some(pattern) = s.lang.unresolved.clone() else {
            return Ok(None);
        };
        let probe = s.root.join(IMPORT_PROBE);
        let text: String = packages.iter().map(|p| format!("import {p}\n")).collect();
        s.server.show(&probe, &text);
        let diagnostics = s.server.diagnostics(&probe, IMPORT_PROBE)?;
        let unresolved = |(line, package): (u32, &String)| {
            diagnostics.iter().filter(|d| d.line == line).any(|d| {
                let said = format!("[{}] {}", d.code.as_deref().unwrap_or(""), d.message);
                pattern.captures(&said).and_then(|c| c.name("module")).is_some_and(|m| m.as_str() == package)
            })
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
        // a name or a dotted name is asked where its last name is, in the file the server has checked; any other
        // expression is bound to a fresh name in a rewritten copy, which the server checks again
        let named_at: HashMap<usize, usize> =
            ranges.iter().enumerate().filter_map(|(n, &(a, b))| last_name(&text, a, b).map(|at| (n, at))).collect();
        let direct: Vec<_> = named_at
            .iter()
            .map(|(&n, &at)| (n, s.server.locations("typeDefinition", path, position(&text, at))))
            .collect();
        let mut by_name: HashMap<usize, Vec<Loc>> = HashMap::new();
        for (n, w) in direct {
            by_name.insert(n, w()?.into_iter().map(|l| l.0).collect());
        }
        let mut unchecked: HashSet<usize> = HashSet::new();
        let mut base_errors: Option<Vec<usize>> = None;
        let rest = || (0..ranges.len()).filter(|n| !named_at.contains_key(n));
        let results = loop {
            let active: Vec<usize> = rest().filter(|n| !unchecked.contains(n)).collect();
            if active.is_empty() {
                break HashMap::new();
            }
            let shown = bind(&text, &ranges, |n| active.contains(&n));
            let (errors, results) = ask_types(s, path, &shown, &active)?;
            if errors.is_empty() {
                break results;
            }
            let base = match &base_errors {
                Some(b) => b.clone(),
                None => base_errors.insert(errors_of(s, path, &text)?).clone(),
            };
            // a binding an error falls in (one of the file's own excepted), else each alone
            let within =
                |n: usize, at: usize| shown.opens[n].zip(shown.closes[n]).is_some_and(|(o, c)| o <= at && at < c + 2);
            let blamed: Vec<usize> = active
                .iter()
                .copied()
                .filter(|&n| errors.iter().any(|&e| within(n, e)))
                .filter(|&n| !base.iter().any(|&e| ranges[n].0 <= e && e < ranges[n].1))
                .collect();
            let unparsable = if errors.len() <= base.len() {
                Vec::new()
            } else if blamed.is_empty() {
                unparsable(s, path, &active, base.len(), |n| bind(&text, &ranges, |m| m == n).text)?
            } else {
                blamed
            };
            if unparsable.is_empty() {
                // the errors are not one binding's: answer with what was found
                s.server.show(path, &shown.text);
                break results;
            }
            unchecked.extend(unparsable);
        };
        if rest().next().is_some() {
            s.server.show(path, &text);
        }
        let mut results = results;
        results.extend(by_name);
        if !unchecked.is_empty() {
            // where binding in place is not Python (a comprehension's iterable, an annotation): a probe name
            let base = base_errors.unwrap_or_default();
            for (n, locs) in probed(s, (path, &text), &ranges, &unchecked, &base)? {
                results.insert(n, locs);
                unchecked.remove(&n);
            }
            s.server.show(path, &text);
        }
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

/// Where the syntax errors are, and each range's type definitions.
type Answered = (Vec<usize>, HashMap<usize, Vec<Loc>>);

/// Shows `shown` and asks the type definition of each `active` binding: the syntax errors of `shown` and what each
/// binding's type is defined by. Code that is not an expression (a parameter's or a keyword argument's name) makes
/// the binding unparsable: its type cannot be asked (asked with the types, in one go).
fn ask_types(
    s: &mut TypeService<Python>,
    path: &Path,
    shown: &Overlay,
    active: &[usize],
) -> Result<Answered, ServerError> {
    s.server.show(path, &shown.text);
    let syntax = s.server.syntax_errors(path);
    let waits: Vec<_> = active
        .iter()
        .filter_map(|&n| Some((n, shown.opens[n]?)))
        .map(|(n, open)| (n, s.server.locations("typeDefinition", path, position(&shown.text, open + 3))))
        .collect();
    let errors: Vec<usize> = syntax()?.into_iter().map(|p| index_of(&shown.text, p)).collect();
    let mut results = HashMap::new();
    for (n, w) in waits {
        results.insert(n, w()?.into_iter().map(|l| l.0).collect());
    }
    Ok((errors, results))
}

/// The types of the `ns` expressions bound in place could not be asked of, each bound instead to a probe name on a
/// line of its own just before its statement (`__forge_h<n> = (<expr>)`, above its decorators, at its indentation),
/// as the enclosing scope evaluates a comprehension's first iterable and an annotation: all at once, less those a
/// syntax error beyond the file's own (`base`) falls in; each alone when the errors fall in none.
fn probed(
    s: &mut TypeService<Python>,
    (path, text): (&Path, &str),
    ranges: &[(usize, usize)],
    ns: &HashSet<usize>,
    base: &[usize],
) -> Result<Vec<(usize, Vec<Loc>)>, ServerError> {
    let mut ns: Vec<usize> = ns.iter().copied().collect();
    ns.sort_unstable();
    // (whether it adds no syntax error, the probes an error falls in, the answers)
    type Asked = (bool, HashSet<usize>, Vec<(usize, Vec<Loc>)>);
    let ask = |s: &mut TypeService<Python>, ns: &[usize]| -> Result<Asked, ServerError> {
        let (shown, probes) = probe(text, ranges, ns);
        s.server.show(path, &shown);
        let syntax = s.server.syntax_errors(path);
        let waits: Vec<_> =
            probes.iter().map(|p| (p.0, s.server.locations("typeDefinition", path, position(&shown, p.1)))).collect();
        let errors: Vec<usize> = syntax()?.into_iter().map(|p| index_of(&shown, p)).collect();
        let mut out = Vec::new();
        for (n, w) in waits {
            out.push((n, w()?.into_iter().map(|l| l.0).collect()));
        }
        let blamed = probes.iter().filter(|p| errors.iter().any(|&e| p.2 <= e && e < p.3)).map(|p| p.0).collect();
        Ok((errors.len() <= base.len(), blamed, out))
    };
    while !ns.is_empty() {
        let (fine, blamed, out) = ask(s, &ns)?;
        if fine {
            return Ok(out);
        }
        if blamed.is_empty() {
            let mut out = Vec::new();
            for n in ns {
                let (fine, _, one) = ask(s, &[n])?;
                out.extend(one.into_iter().filter(|_| fine));
            }
            return Ok(out);
        }
        ns.retain(|n| !blamed.contains(n));
    }
    Ok(Vec::new())
}

/// `text` with each of `ns`'s expressions bound to a probe name before its statement, and each probe's
/// (n, where its name is, where its line starts, where it ends).
fn probe(text: &str, ranges: &[(usize, usize)], ns: &[usize]) -> (String, Vec<(usize, usize, usize, usize)>) {
    let b = text.as_bytes();
    let mut starts = Vec::new();
    let mut i = 0;
    while i < b.len() {
        starts.push(i);
        i = line_end(b, i, false) + 1;
    }
    let indent = |at: usize| text[at..].len() - text[at..].trim_start_matches([' ', '\t']).len();
    let mut inserts: Vec<(usize, usize, usize, String)> = ns
        .iter()
        .map(|&n| {
            let (a, e) = ranges[n];
            let mut k = starts.partition_point(|&st| st <= a).saturating_sub(1);
            while k > 0 && text[starts[k - 1] + indent(starts[k - 1])..].starts_with('@') {
                k -= 1;
            }
            let at = starts.get(k).copied().unwrap_or(0);
            let pad = indent(at);
            (at, n, pad, format!("{}__forge_h{n} = ({})\n", &text[at..at + pad], &text[a..e]))
        })
        .collect();
    inserts.sort();
    let (mut out, mut probes, mut last) = (String::new(), Vec::new(), 0);
    for (at, n, pad, line) in inserts {
        out.push_str(&text[last..at]);
        probes.push((n, out.len() + pad, out.len(), out.len() + line.len()));
        out.push_str(&line);
        last = at;
    }
    out.push_str(&text[last..]);
    (out, probes)
}

/// Where the syntax errors of `text` shown as `path` are.
fn errors_of(s: &mut TypeService<Python>, path: &Path, text: &str) -> Result<Vec<usize>, ServerError> {
    s.server.show(path, text);
    Ok(s.server.syntax_errors(path)()?.into_iter().map(|p| index_of(text, p)).collect())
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
        if errors_of(s, path, &alone(n))?.len() > base {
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
        todo.extend(as_array(&sup));
    }
    Ok(out)
}

/// The text with the expressions of the ranges `active` takes each bound to a fresh name
/// (`(__forge_t<n> := (<expr>))`).
fn bind(text: &str, ranges: &[(usize, usize)], active: impl Fn(usize) -> bool) -> Overlay {
    overlay(text, ranges, active, |n| (format!("(__forge_t{n} := ("), "))".to_owned()))
}

/// Where the last name of `text[start..end]` starts, when that range is a name or a dotted name used as an
/// expression (`log`, `self.logger`, `pydantic.TypeAdapter`): not a target or a keyword argument (`= …` after it),
/// an annotated name (`: …` after it), nor a name a statement declares (`def`, `class`, `import`, `as`, `for` …
/// before it).
fn last_name(text: &str, start: usize, end: usize) -> Option<usize> {
    let range = text.get(start..end)?;
    let names = range.split('.').collect::<Vec<_>>();
    let is_name = |w: &str| {
        let mut c = w.chars();
        c.next().is_some_and(|f| f.is_alphabetic() || f == '_') && c.all(|ch| ch.is_alphanumeric() || ch == '_')
    };
    if !names.iter().all(|w| is_name(w)) {
        return None;
    }
    let after = text[end..].trim_start_matches([' ', '\t']);
    if (after.starts_with('=') && !after.starts_with("==")) || after.starts_with(':') {
        return None;
    }
    let before = text[..start].trim_end_matches([' ', '\t']);
    let word = before.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("");
    if ["def", "class", "import", "from", "as", "for", "global", "nonlocal", "lambda"].contains(&word) {
        return None;
    }
    Some(end - names.last().map_or(0, |w| w.len()))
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

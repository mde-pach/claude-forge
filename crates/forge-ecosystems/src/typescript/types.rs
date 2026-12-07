//! The typescript pack's `type-service` code `typescript` (spec 06, "The type service"; resolution 116): what it
//! asks the project's own TypeScript, started through the SDK's language clients as the tool's `serve.types` entry
//! says (7 and later: the native compiler's language server, `protocol: lsp`; 5 and 6: tsserver,
//! `protocol: tsserver`). Its own: the two servers behind one [`TsProtocol`] (tsserver in [`super::tsserver`]),
//! the declaration scanner ([`super::tsscan`]) for names, heritage and bindings, a declaration's package
//! and module from its file (`node_modules`, `@types`, TypeScript's lib files), and the deprecated diagnostics.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use forge_core::file_uri::{path_of, uri};
use forge_sdk::Ports;
use forge_sdk::types::{
    ConfigureInput, Configured, Decl, Findings, Found, LanguageClients, ServerError, ServerLaunch, TypeServer,
    TypeServiceCode,
};
use serde_json::{Value, json};

use super::tsscan::{NameAt, alias_members, heritage, in_import, key_position, name_at, skip_trivia, top_level_names};
use super::tsserver::TsServer;
use crate::lsp::{Loc, Locations, Lsp, Pos, Protocol, as_array, index_of, position, read_text, same_file};
use crate::type_server::{Item, Language, Overlay, TypeService, overlay, push_new, slots};

/// The `type-service` code `typescript`.
pub(crate) const TYPESCRIPT: TypeServiceCode = TypeServiceCode { start, configure };

/// The servers take no settings of this code's (`configuration` and `configure` are the entry's).
fn configure(_: &ConfigureInput<'_>, _: &Ports<'_>) -> Configured {
    Configured::default()
}

fn start(
    launch: &ServerLaunch,
    clients: &dyn LanguageClients,
    _: &Ports<'_>,
) -> Result<Box<dyn TypeServer>, ServerError> {
    // the server entry's `protocol`: `tsserver` (TypeScript 6 and older), else LSP
    let server: Box<dyn TsProtocol> = if launch.server.protocol.as_deref() == Some("tsserver") {
        Box::new(TsServer::start(launch, clients)?)
    } else {
        // TypeScript's syntax errors are its diagnostics 1000–1999
        let syntax = |d: &Value| d["code"].as_i64().is_some_and(|c| (1000..2000).contains(&c));
        Box::new(Lsp::start(launch, clients, syntax)?)
    };
    let deprecated = launch.server.deprecated.to_vec();
    let preload = preload(&launch.root, &launch.files);
    Ok(Box::new(TypeService::new(&launch.root, server, TypeScript { deprecated }, preload)))
}

/// One source file of each tsconfig project among the unit's files, so the server loads them early.
fn preload(root: &Path, files: &[String]) -> Vec<PathBuf> {
    let is_source = |f: &str| {
        [".ts", ".tsx", ".mts", ".cts"].iter().any(|e| f.ends_with(e))
            && ![".d.ts", ".d.mts", ".d.cts"].iter().any(|e| f.ends_with(e))
    };
    let sources: Vec<&String> = files.iter().filter(|f| is_source(f)).collect();
    let mut picked: Vec<PathBuf> = Vec::new();
    for t in files.iter().filter(|f| f.as_str() == "tsconfig.json" || f.ends_with("/tsconfig.json")) {
        let dir = t.strip_suffix("tsconfig.json").unwrap_or("");
        if let Some(s) = sources.iter().find(|s| s.starts_with(dir)) {
            let p = root.join(s.as_str());
            if !picked.contains(&p) {
                picked.push(p);
            }
        }
    }
    picked
}

/// An inlay hint: where it is and its parts (with the declaration a part names).
pub(super) struct Hint {
    pub(super) pos: Pos,
    pub(super) parts: Vec<(String, Option<Loc>)>,
}

/// What the TypeScript service asks beyond what both languages ask, of either server.
pub(super) trait TsProtocol: Protocol {
    /// The inlay hints between `start` and `end` of what it has for `file`.
    fn inlay_hints(&self, file: &Path, start: Pos, end: Pos) -> Result<Vec<Hint>, ServerError>;
    /// The ranges of its diagnostics of `file` whose code is one of `codes`.
    fn deprecated_ranges(&self, file: &Path, codes: &[i64]) -> Result<Vec<(Pos, Pos)>, ServerError>;
    /// Whether what is at `pos` of `file` is deprecated.
    fn deprecated_at(&self, file: &Path, pos: Pos) -> Result<bool, ServerError>;
    /// Makes `file` (its text `text`) part of a project before its names are asked of.
    fn adopt(&mut self, _file: &Path, _text: &str) {}
}

impl TsProtocol for Lsp {
    fn inlay_hints(&self, file: &Path, start: Pos, end: Pos) -> Result<Vec<Hint>, ServerError> {
        let range = json!({"start": start.json(), "end": end.json()});
        let r = self
            .request("textDocument/inlayHint", json!({"textDocument": {"uri": uri(file)}, "range": range}))
            .wait()?;
        Ok(as_array(&r)
            .iter()
            .filter_map(|h| {
                let pos = Pos::from_json(&h["position"])?;
                let parts = match &h["label"] {
                    Value::Array(parts) => parts
                        .iter()
                        .map(|p| {
                            let loc = p.get("location").and_then(|l| {
                                Some(Loc {
                                    uri: l["uri"].as_str()?.to_owned(),
                                    pos: Pos::from_json(&l["range"]["start"])?,
                                })
                            });
                            (p["value"].as_str().unwrap_or("").to_owned(), loc)
                        })
                        .collect(),
                    l => vec![(l.as_str().unwrap_or("").to_owned(), None)],
                };
                Some(Hint { pos, parts })
            })
            .collect())
    }

    fn deprecated_ranges(&self, file: &Path, codes: &[i64]) -> Result<Vec<(Pos, Pos)>, ServerError> {
        let r = self.report(file).wait()?;
        Ok(as_array(&r["items"])
            .iter()
            .filter(|d| {
                let c = d["code"].as_i64().or_else(|| d["code"].as_str().and_then(|s| s.parse().ok()));
                c.is_some_and(|c| codes.contains(&c))
            })
            .filter_map(|d| Some((Pos::from_json(&d["range"]["start"])?, Pos::from_json(&d["range"]["end"])?)))
            .collect())
    }

    fn deprecated_at(&self, file: &Path, pos: Pos) -> Result<bool, ServerError> {
        let r = self.at("textDocument/hover", file, pos).wait()?;
        let c = &r["contents"];
        let text = match c {
            Value::String(s) => s.clone(),
            Value::Array(a) => a
                .iter()
                .map(|x| x.as_str().or_else(|| x["value"].as_str()).unwrap_or(""))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => c["value"].as_str().unwrap_or("").to_owned(),
        };
        Ok(text.starts_with("*@deprecated*") || text.contains("\n*@deprecated*"))
    }
}

/// TypeScript's language: the codes of the diagnostics for a deprecated use (the entry's `deprecated`).
struct TypeScript {
    deprecated: Vec<i64>,
}

impl Language for TypeScript {
    type Server = dyn TsProtocol;
    const SEPARATOR: char = '/';
    const DOLLAR: bool = true;
    const DEPENDENCIES: &'static str = "/node_modules/";

    fn decl(s: &TypeService<TypeScript>, file: &Path, body: &str, loc: &Loc, _: bool) -> Decl {
        let (package, module) = declared_in(&s.root, file);
        Decl { package, module, name: name_at(body, index_of(body, loc.pos)).map(|a| a.name) }
    }

    fn in_import(text: &str, i: usize) -> bool {
        in_import(text, i)
    }

    fn called(text: &str, end: usize) -> bool {
        text.as_bytes().get(skip_trivia(text, end)).is_some_and(|c| b"(<`".contains(c))
    }

    fn check(
        s: &mut TypeService<TypeScript>,
        file: &Path,
        wanted: &[Item],
        named: &[Item],
    ) -> Result<Findings, ServerError> {
        let text = read_text(file).ok_or_else(|| ServerError::Failed(format!("cannot read {}", file.display())))?;
        if wanted.is_empty() {
            s.sync(file)?;
            return s.declared(file, &text, named, (&text, &[]));
        }
        let (ranges, slot) = slots(&text, wanted);
        let mut unchecked: HashSet<usize> = HashSet::new();
        let (shown, results) = loop {
            let shown = overlay(&text, &ranges, |n| !unchecked.contains(&n), wrapping);
            // the server keeps this version until the file changes: the wrapping binds no name, so what other
            // files see of this one is unchanged
            s.show(file, &shown.text);
            let (results, unknown) = type_definitions(s, file, &shown, &unchecked)?;
            let Some(first) = first_unbound(s, file, &shown, &ranges, &unknown)? else {
                break (shown, results);
            };
            unchecked.insert(first);
        };
        let types = results.into_iter().enumerate().map(|(n, r)| (!unchecked.contains(&n)).then_some(r)).collect();
        let types = s.types_found(wanted, &slot, types)?;
        let mut found = s.declared(file, &text, named, (&shown.text, &shown.events))?;
        found.extend(types);
        Ok(found)
    }

    fn hierarchy(s: &mut TypeService<TypeScript>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
        hierarchy(s, loc)
    }

    /// Whether each name is a use of a deprecated declaration.
    fn deprecated(s: &mut TypeService<TypeScript>, file: &Path, items: &[Item]) -> Result<Findings, ServerError> {
        let text = s.sync(file)?;
        let ranges: Vec<(usize, usize)> = s
            .server
            .deprecated_ranges(file, &s.lang.deprecated)?
            .into_iter()
            .map(|(a, b)| (index_of(&text, a), index_of(&text, b)))
            .collect();
        let mut found = HashMap::new();
        for (n, v, a, b) in items {
            let (a, b) = (*a, *b);
            let mut deprecated = ranges.iter().any(|&(rs, re)| rs < b && a < re);
            if !deprecated && key_position(&text, a, b) && s.server.deprecated_at(file, position(&text, a))? {
                // a key that declares the property (an interface or type member) is not a use of it
                let defs = s.server.locations("definition", file, position(&text, a))()?;
                deprecated =
                    !defs.iter().any(|(l, _)| same_file(&path_of(&l.uri), file) && index_of(&text, l.pos) == a);
            }
            found.insert((*n, v.clone()), Found::Deprecated(deprecated));
        }
        Ok(found)
    }

    fn warm(s: &mut TypeService<TypeScript>, file: &Path) {
        if s.sync(file).is_ok() {
            let _ = s.server.locations("typeDefinition", file, Pos::default())();
        }
    }
}

/// What wraps range `n` as the default of an arrow's parameter: `((__forge_t<n> = (<expr>)) => __forge_t<n>)()`.
fn wrapping(n: usize) -> (String, String) {
    (format!("((__forge_t{n} = ("), format!(")) => __forge_t{n})()"))
}

/// Where the parameter of range `n` is named in the overlay.
fn anchor(shown: &Overlay, n: usize) -> Option<(usize, usize)> {
    shown.opens[n].map(|o| (o + 2, o + 2 + format!("__forge_t{n}").len()))
}

/// The type definitions of each range's parameter (its type's members' when it has none of its own), and the
/// ranges checked with none.
fn type_definitions(
    s: &TypeService<TypeScript>,
    file: &Path,
    shown: &Overlay,
    unchecked: &HashSet<usize>,
) -> Result<(Vec<Vec<Loc>>, Vec<usize>), ServerError> {
    let at = |a: usize| position(&shown.text, a + 1);
    let waits: Vec<Option<Locations>> = (0..shown.opens.len())
        .map(|n| anchor(shown, n).map(|(a, _)| s.server.locations("typeDefinition", file, at(a))))
        .collect();
    let mut results: Vec<Vec<Loc>> = Vec::new();
    for w in waits {
        results.push(w.map(|w| w()).transpose()?.unwrap_or_default().into_iter().map(|l| l.0).collect());
    }
    let mut unknown = Vec::new();
    for (n, r) in results.iter_mut().enumerate().filter(|(n, r)| r.is_empty() && !unchecked.contains(n)) {
        if let Some(a) = anchor(shown, n) {
            *r = type_of_intersection(s, file, &shown.text, a)?;
        }
        if r.is_empty() {
            unknown.push(n);
        }
    }
    Ok((results, unknown))
}

/// Of the `unknown` ranges, the first whose binding the parser rejects (a syntax error in the code it inserts).
fn first_unbound(
    s: &TypeService<TypeScript>,
    file: &Path,
    shown: &Overlay,
    ranges: &[(usize, usize)],
    unknown: &[usize],
) -> Result<Option<usize>, ServerError> {
    if unknown.is_empty() {
        return Ok(None);
    }
    let errors: Vec<usize> = s.server.syntax_errors(file)()?.into_iter().map(|p| index_of(&shown.text, p)).collect();
    let inserted = |n: usize| -> Option<[(usize, usize); 2]> {
        let ((open, close), (o, c)) = ((shown.opens[n]?, shown.closes[n]?), wrapping(n));
        Some([(open, open + o.len()), (close, close + c.len())])
    };
    let rejected = |n: &usize| {
        inserted(*n).is_some_and(|spans| errors.iter().any(|&i| spans.iter().any(|&(a, b)| a <= i && i < b)))
    };
    Ok(unknown.iter().copied().filter(rejected).min_by_key(|&n| ranges[n].0))
}

/// A declaration file's path without its extension.
fn without_ext(s: &str) -> String {
    let exts = [".d.ts", ".d.mts", ".d.cts", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];
    exts.iter().find_map(|e| s.strip_suffix(e)).unwrap_or(s).to_owned()
}

/// The name of one of TypeScript's own lib files (shipped in typescript or its native `@typescript/*` package), from
/// its path's segments under `node_modules`.
fn lib_file<'a>(segs: &[&'a str]) -> Option<&'a str> {
    let off = match segs {
        ["typescript", ..] => 1,
        ["@typescript", _, ..] => 2,
        _ => return None,
    };
    match segs.get(off..)? {
        ["lib", f] if f.starts_with("lib.") => f.strip_suffix(".d.ts"),
        _ => None,
    }
}

/// [package, module] of a declaration file.
fn declared_in(root: &Path, file: &Path) -> (Option<String>, Option<String>) {
    let p = file.to_string_lossy().replace('\\', "/");
    let Some(i) = p.rfind("/node_modules/") else {
        let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        return (None, real.strip_prefix(root).ok().map(|r| without_ext(&r.to_string_lossy())));
    };
    let segs: Vec<&str> = p[i + "/node_modules/".len()..].split('/').collect();
    if let Some(name) = lib_file(&segs) {
        return (Some("typescript".into()), Some(format!("typescript/lib/{name}")));
    }
    let n = if segs[0].starts_with('@') && segs.len() > 1 { 2 } else { 1 };
    let pkg = segs[..n].join("/");
    // a package's types in `@types`: `@types/<scope>__<name>` for `@<scope>/<name>`
    let pkg = match pkg.strip_prefix("@types/") {
        Some(t) => t.split_once("__").map_or_else(|| t.to_owned(), |(a, b)| format!("@{a}/{b}")),
        None => pkg,
    };
    let module = format!("{pkg}/{}", without_ext(&segs[n..].join("/")));
    (Some(pkg), Some(module))
}

/// The offsets of the names a declaration's type is made of: an alias's members, a class's or interface's heritage.
fn bases(text: &str, at: &NameAt) -> Vec<usize> {
    match at.end {
        None => Vec::new(),
        Some(e) if at.alias => alias_members(text, e),
        Some(e) => heritage(text, e),
    }
}

/// The declarations of the type declared at `loc` and of its supertypes, transitively.
fn hierarchy(s: &mut TypeService<TypeScript>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
    let mut out: Vec<Decl> = Vec::new();
    let mut seen = HashSet::new();
    let mut todo = vec![loc.clone()];
    while let Some(l) = todo.pop().filter(|_| seen.len() < 64) {
        if !seen.insert(l.clone()) {
            continue;
        }
        let file = path_of(&l.uri);
        let Some((at, text)) = read_text(&file).and_then(|text| Some((name_at(&text, index_of(&text, l.pos))?, text)))
        else {
            continue;
        };
        let (package, module) = declared_in(&s.root, &file);
        push_new(&mut out, Decl { package, module, name: Some(at.name.clone()) });
        let bases = bases(&text, &at);
        if !bases.is_empty() {
            s.server.adopt(&file, &text);
        }
        let defs: Vec<_> = bases.iter().map(|b| s.server.locations("definition", &file, position(&text, *b))).collect();
        for d in defs {
            todo.extend(d()?.into_iter().map(|l| l.0));
        }
    }
    Ok(out)
}

/// The declarations of the top-level members of the type of the parameter at `start..end` of the overlay, from its
/// inlay hint (the type as the checker prints it, linked).
fn type_of_intersection(
    s: &TypeService<TypeScript>,
    file: &Path,
    overlay: &str,
    (start, end): (usize, usize),
) -> Result<Vec<Loc>, ServerError> {
    let at = position(overlay, end);
    let hints = s.server.inlay_hints(file, position(overlay, start), at)?;
    let Some(hint) = hints.into_iter().find(|h| h.pos == at) else {
        return Ok(Vec::new());
    };
    let mut text = String::new();
    let mut named: HashMap<usize, Loc> = HashMap::new();
    for (t, loc) in hint.parts {
        if let Some(l) = loc {
            named.insert(text.len(), l);
        }
        text.push_str(&t);
    }
    let from = text.find(':').map_or(0, |i| i + 1);
    Ok(top_level_names(&text, from, text.len(), &HashSet::new())
        .into_iter()
        .filter_map(|i| named.get(&i).cloned())
        .collect())
}

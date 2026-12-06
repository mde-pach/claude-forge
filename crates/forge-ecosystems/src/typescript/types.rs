//! The typescript pack's `type-service` code `typescript` (spec 06, "The type service"; resolution 116): what it
//! asks the project's own TypeScript, started through the SDK's language clients as the tool's `serve.types` entry
//! says (7 and later: the native compiler's language server, `protocol: lsp`; 5 and 6: tsserver,
//! `protocol: tsserver`). Its own: the two servers' requests behind one interface, the declaration scanner
//! ([`super::tsscan`]) for names, heritage and bindings, a declaration's package and module from its file
//! (`node_modules`, `@types`, TypeScript's lib files), the deprecated diagnostics, and a change's importers
//! (tsserver's `fileReferences`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use forge_sdk::Ports;
use forge_sdk::types::{
    Ask, ConfigureInput, Configured, Decl, DiagFile, DiagSeverity, Diagnostic, FileDiagnostics, Findings, Found, Known,
    LanguageClients, LanguageConnection, Match, Pending, ServerError, ServerLaunch, TypeServer, TypeServiceCode,
};
use serde_json::{Value, json};

use super::tsscan::{
    alias_members, bindings, heritage, in_import, key_position, name_at, skip_trivia, top_level_names,
};
use crate::lsp::{
    Loc, Pos, as_array, diagnostic, index_of, last_word, path_of, position, read_text, same_file, uri, utf16_index,
};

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
    let root = std::fs::canonicalize(&launch.root).unwrap_or_else(|_| launch.root.clone());
    let section = &launch.section;
    let tsserver = section.get("protocol").and_then(Value::as_str) == Some("tsserver");
    let deprecated: Vec<i64> =
        section.get("deprecated").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect();
    let conn = clients.start(launch)?;
    let mut name = conn.describe();
    if tsserver {
        let configure = section.get("configure").cloned().unwrap_or_else(|| json!({}));
        conn.request("configure", configure)
            .wait()
            .map_err(|e| ServerError::Failed(format!("{name} did not start: {e}")))?;
        if let Ok(status) = conn.request("status", json!({})).wait()
            && let Some(v) = status.get("version").and_then(Value::as_str)
        {
            name = format!("{} {v}", name.split(' ').next().unwrap_or(""));
        }
    }
    let server = Server { conn, tsserver, deprecated, shown: HashMap::new() };
    Ok(Box::new(TypeScript { root, server, texts: HashMap::new(), cache: HashMap::new(), name }))
}

fn failed(e: impl std::fmt::Display) -> ServerError {
    ServerError::Failed(e.to_string())
}

type Later<T> = Box<dyn FnOnce() -> Result<T, ServerError>>;

/// An inlay hint: where it is and its parts (with the declaration a part names).
struct Hint {
    pos: Pos,
    parts: Vec<(String, Option<Loc>)>,
}

/// The server, either protocol, through one interface; positions and results as LSP.
struct Server {
    conn: Box<dyn LanguageConnection>,
    tsserver: bool,
    /// The codes of the diagnostics for a deprecated use (the entry's `deprecated`).
    deprecated: Vec<i64>,
    /// What it was last shown, by file.
    shown: HashMap<PathBuf, String>,
}

fn ts_pos(p: &Value) -> Pos {
    let n = |k: &str| u32::try_from(p[k].as_u64().unwrap_or(1).saturating_sub(1)).unwrap_or(u32::MAX);
    Pos { line: n("line"), character: n("offset") }
}

fn file_uri(f: &str) -> String {
    uri(Path::new(f))
}

fn ts_at(file: &Path, pos: Pos) -> Value {
    json!({"file": file, "line": pos.line + 1, "offset": pos.character + 1})
}

impl Server {
    fn show(&mut self, file: &Path, text: &str) {
        self.conn.show(file, text);
        self.shown.insert(file.to_path_buf(), text.to_owned());
    }

    fn request(&self, method: &str, params: Value) -> Pending {
        self.conn.request(method, params)
    }

    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Later<Vec<Loc>> {
        if self.tsserver {
            let p = self.request(method, ts_at(file, pos));
            return Box::new(move || {
                Ok(as_array(&p.wait()?)
                    .iter()
                    .filter_map(|s| Some(Loc { uri: file_uri(s["file"].as_str()?), pos: ts_pos(&s["start"]) }))
                    .collect())
            });
        }
        let p = self.request(
            &format!("textDocument/{method}"),
            json!({"textDocument": {"uri": uri(file)}, "position": pos.json()}),
        );
        Box::new(move || {
            Ok(as_array(&p.wait()?)
                .iter()
                .filter_map(|l| {
                    let u = l.get("targetUri").or_else(|| l.get("uri"))?.as_str()?;
                    let rg =
                        l.get("targetSelectionRange").or_else(|| l.get("targetRange")).or_else(|| l.get("range"))?;
                    Some(Loc { uri: u.to_owned(), pos: Pos::from_json(&rg["start"])? })
                })
                .collect())
        })
    }

    fn type_definition(&self, file: &Path, pos: Pos) -> Later<Vec<Loc>> {
        self.locations("typeDefinition", file, pos)
    }

    fn definition(&self, file: &Path, pos: Pos) -> Later<Vec<Loc>> {
        self.locations("definition", file, pos)
    }

    /// The positions of the file's syntax errors (TypeScript's diagnostics 1000–1999).
    fn syntax_errors(&self, file: &Path) -> Result<Vec<Pos>, ServerError> {
        if self.tsserver {
            let r = self.request("syntacticDiagnosticsSync", json!({"file": file})).wait()?;
            return Ok(as_array(&r).iter().map(|d| ts_pos(&d["start"])).collect());
        }
        let r = self.conn.diagnostics(file).wait()?;
        Ok(as_array(&r["items"])
            .iter()
            .filter(|d| d["code"].as_i64().is_some_and(|c| (1000..2000).contains(&c)))
            .filter_map(|d| Pos::from_json(&d["range"]["start"]))
            .collect())
    }

    fn inlay_hints(&self, file: &Path, start: Pos, end: Pos) -> Result<Vec<Hint>, ServerError> {
        if self.tsserver {
            let text = self.shown.get(file).cloned().unwrap_or_default();
            let a = utf16_index(&text, index_of(&text, start));
            let b = utf16_index(&text, index_of(&text, end));
            let r = self
                .request("provideInlayHints", json!({"file": file, "start": a, "length": b.saturating_sub(a)}))
                .wait()?;
            return Ok(as_array(&r)
                .iter()
                .map(|h| {
                    let parts = match h.get("displayParts").and_then(Value::as_array) {
                        Some(parts) => parts
                            .iter()
                            .map(|p| {
                                let loc = p.get("span").and_then(|s| {
                                    Some(Loc { uri: file_uri(s["file"].as_str()?), pos: ts_pos(&s["start"]) })
                                });
                                (p["text"].as_str().unwrap_or("").to_owned(), loc)
                            })
                            .collect(),
                        None => vec![(h["text"].as_str().unwrap_or("").to_owned(), None)],
                    };
                    Hint { pos: ts_pos(&h["position"]), parts }
                })
                .collect());
        }
        let r = self
            .request(
                "textDocument/inlayHint",
                json!({"textDocument": {"uri": uri(file)}, "range": {"start": start.json(), "end": end.json()}}),
            )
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

    fn deprecated_ranges(&self, file: &Path) -> Result<Vec<(Pos, Pos)>, ServerError> {
        if self.tsserver {
            let r = self.request("suggestionDiagnosticsSync", json!({"file": file})).wait()?;
            return Ok(as_array(&r)
                .iter()
                .filter(|d| d["code"].as_i64().is_some_and(|c| self.deprecated.contains(&c)))
                .map(|d| (ts_pos(&d["start"]), ts_pos(&d["end"])))
                .collect());
        }
        let r = self.conn.diagnostics(file).wait()?;
        Ok(as_array(&r["items"])
            .iter()
            .filter(|d| {
                let c = d["code"].as_i64().or_else(|| d["code"].as_str().and_then(|s| s.parse().ok()));
                c.is_some_and(|c| self.deprecated.contains(&c))
            })
            .filter_map(|d| Some((Pos::from_json(&d["range"]["start"])?, Pos::from_json(&d["range"]["end"])?)))
            .collect())
    }

    fn deprecated_at(&self, file: &Path, pos: Pos) -> Result<bool, ServerError> {
        if self.tsserver {
            let r = self.request("quickinfo", ts_at(file, pos)).wait()?;
            return Ok(r["kindModifiers"].as_str().unwrap_or("").split(',').any(|m| m == "deprecated"));
        }
        let r = self
            .request("textDocument/hover", json!({"textDocument": {"uri": uri(file)}, "position": pos.json()}))
            .wait()?;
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

    /// The files that reference `file` (import it), as tsserver's `fileReferences` gives them; none for a server
    /// without it (TypeScript 7's).
    fn file_references(&self, file: &Path) -> Option<Result<Vec<PathBuf>, ServerError>> {
        if !self.tsserver {
            return None;
        }
        Some(
            self.request("fileReferences", json!({"file": file}))
                .wait()
                .map(|r| as_array(&r["refs"]).iter().filter_map(|x| x["file"].as_str().map(PathBuf::from)).collect()),
        )
    }

    /// The errors and warnings of what the server has for `file`.
    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError> {
        if !self.tsserver {
            let r = self.conn.diagnostics(file).wait()?;
            return Ok(as_array(&r["items"])
                .iter()
                .filter(|d| d["severity"].as_u64().is_none_or(|s| s <= 2))
                .map(|d| diagnostic(rel, d))
                .collect());
        }
        let syn = self.request("syntacticDiagnosticsSync", json!({"file": file}));
        let sem = self.request("semanticDiagnosticsSync", json!({"file": file}));
        let mut out = Vec::new();
        for d in as_array(&syn.wait()?).iter().chain(as_array(&sem.wait()?).iter()) {
            let p = ts_pos(&d["start"]);
            let severity = match d["category"].as_str() {
                Some("warning") => DiagSeverity::Warning,
                Some("suggestion" | "message") => continue,
                _ => DiagSeverity::Error,
            };
            out.push(Diagnostic {
                path: rel.to_owned(),
                line: p.line + 1,
                column: p.character + 1,
                severity,
                code: d["code"].as_i64().map(|c| c.to_string()),
                message: d["text"].as_str().unwrap_or("").split('\n').collect::<Vec<_>>().join(" "),
            });
        }
        Ok(out)
    }
}

/// Most importers [`TypeServer::check`] follows; beyond, `tsc` checks the project.
const IMPORTERS_MAX: usize = 300;

/// Most files [`TypeServer::preload`] walks the repository for before it stops looking.
const PRELOAD_WALK_MAX: usize = 20_000;

/// A diagnostic without its position: the same error in an importer whose lines did not move.
fn key(d: &Diagnostic) -> (String, Option<String>, String) {
    (d.path.clone(), d.code.clone(), d.message.clone())
}

type Item = (usize, String, usize, usize);

struct TypeScript {
    root: PathBuf,
    server: Server,
    texts: HashMap<PathBuf, String>,
    cache: HashMap<Loc, Vec<Decl>>,
    name: String,
}

impl TypeScript {
    fn sync(&mut self, file: &Path) -> Result<String, ServerError> {
        let text = read_text(file).ok_or_else(|| failed(format!("cannot read {}", file.display())))?;
        if self.texts.get(file) != Some(&text) {
            self.server.show(file, &text);
            self.texts.insert(file.to_path_buf(), text.clone());
        }
        Ok(text)
    }

    /// [package, module] of a declaration file.
    fn declared_in(&self, file: &Path) -> (Option<String>, Option<String>) {
        let p = file.to_string_lossy().replace('\\', "/");
        let strip = |s: &str| -> String {
            for ext in [".d.ts", ".d.mts", ".d.cts", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"] {
                if let Some(x) = s.strip_suffix(ext) {
                    return x.to_owned();
                }
            }
            s.to_owned()
        };
        let Some(i) = p.rfind("/node_modules/") else {
            let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
            return match real.strip_prefix(&self.root) {
                Ok(r) => (None, Some(strip(&r.to_string_lossy()))),
                Err(_) => (None, None),
            };
        };
        let rest = &p[i + "/node_modules/".len()..];
        let segs: Vec<&str> = rest.split('/').collect();
        // TypeScript's own lib files (shipped in typescript or its native @typescript/* package)
        let lib_pkg = segs[0] == "typescript" || (segs[0] == "@typescript" && segs.len() > 1);
        if lib_pkg {
            let off = if segs[0] == "typescript" { 1 } else { 2 };
            if segs.len() == off + 2
                && segs[off] == "lib"
                && segs[off + 1].starts_with("lib.")
                && segs[off + 1].ends_with(".d.ts")
            {
                let name = segs[off + 1].strip_suffix(".d.ts").unwrap_or(segs[off + 1]);
                return (Some("typescript".into()), Some(format!("typescript/lib/{name}")));
            }
        }
        let mut pkg = if segs[0].starts_with('@') && segs.len() > 1 {
            format!("{}/{}", segs[0], segs[1])
        } else {
            segs[0].to_owned()
        };
        let rest = segs[pkg.split('/').count().min(segs.len())..].join("/");
        if let Some(t) = pkg.strip_prefix("@types/") {
            pkg = match t.split_once("__") {
                Some((a, b)) => format!("@{a}/{b}"),
                None => t.to_owned(),
            };
        }
        let module = format!("{pkg}/{}", strip(&rest));
        (Some(pkg), Some(module))
    }

    /// The declarations of the type declared at `loc` and of its supertypes, transitively.
    fn hierarchy(&mut self, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
        if let Some(c) = self.cache.get(loc) {
            return Ok(c.clone());
        }
        let mut out: Vec<Decl> = Vec::new();
        let mut seen = HashSet::new();
        let mut todo = vec![loc.clone()];
        while let Some(l) = todo.pop() {
            if seen.len() >= 64 {
                break;
            }
            if !seen.insert(l.clone()) {
                continue;
            }
            let file = path_of(&l.uri);
            let (package, module) = self.declared_in(&file);
            let Some(text) = read_text(&file) else {
                continue;
            };
            let Some(at) = name_at(&text, index_of(&text, l.pos)) else {
                continue;
            };
            let d = Decl { package, module, name: Some(at.name.clone()) };
            if !out.contains(&d) {
                out.push(d);
            }
            let bases = match at.end {
                None => Vec::new(),
                Some(e) if at.alias => alias_members(&text, e),
                Some(e) => heritage(&text, e),
            };
            // tsserver follows a package's declaration maps to its shipped sources (`src/client.ts`), a file in
            // none of its projects ("No Project") until it is opened
            if self.server.tsserver && !bases.is_empty() && !self.server.conn.is_open(&file) {
                self.server.show(&file, &text);
            }
            let defs: Vec<_> = bases.iter().map(|b| self.server.definition(&file, position(&text, *b))).collect();
            for d in defs {
                todo.extend(d()?);
            }
        }
        let inside = std::fs::canonicalize(path_of(&loc.uri)).map(|f| f.starts_with(&self.root)).unwrap_or(false);
        if !inside || loc.uri.contains("/node_modules/") {
            self.cache.insert(loc.clone(), out.clone());
        }
        Ok(out)
    }

    fn check_file(&mut self, file: &Path, wanted: &[Item], named: &[Item]) -> Result<Findings, ServerError> {
        let text = read_text(file).ok_or_else(|| failed(format!("cannot read {}", file.display())))?;
        if wanted.is_empty() {
            self.sync(file)?;
            return self.declared(file, &text, named, (&text, &[]));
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
        let (shown, results) = loop {
            let shown = bindings(&text, &ranges, |n| !unchecked.contains(&n));
            // the server keeps this version until the file changes: the wrapping binds no name, so what other
            // files see of this one is unchanged
            self.server.show(file, &shown.overlay);
            self.texts.insert(file.to_path_buf(), shown.overlay.clone());
            let overlay = &shown.overlay;
            let waits: Vec<Option<Later<Vec<Loc>>>> = (0..ranges.len())
                .map(|n| shown.anchors[n].map(|(s, _)| self.server.type_definition(file, position(overlay, s + 1))))
                .collect();
            let mut results: Vec<Vec<Loc>> = Vec::new();
            for w in waits {
                results.push(match w {
                    Some(w) => w()?,
                    None => Vec::new(),
                });
            }
            let mut unknown = Vec::new();
            for (n, r) in results.iter_mut().enumerate() {
                if !r.is_empty() || unchecked.contains(&n) {
                    continue;
                }
                if let Some(a) = shown.anchors[n] {
                    *r = self.type_of_intersection(file, overlay, a)?;
                }
                if r.is_empty() {
                    unknown.push(n);
                }
            }
            // a binding the parser rejects: a syntax error in the code it inserts
            let errors: Vec<usize> = if unknown.is_empty() {
                Vec::new()
            } else {
                self.server.syntax_errors(file)?.into_iter().map(|p| index_of(overlay, p)).collect()
            };
            let inserted = |n: usize| -> Option<[(usize, usize); 2]> {
                let (s, e) = shown.anchors[n]?;
                let r = shown.refs[n]?;
                Some([(s - 2, e + 4), (r - 6, r + format!("__forge_t{n})()").len())])
            };
            let unbound: Vec<usize> = unknown
                .into_iter()
                .filter(|&n| {
                    inserted(n).is_some_and(|spans| errors.iter().any(|&i| spans.iter().any(|&(a, b)| a <= i && i < b)))
                })
                .collect();
            let Some(first) = unbound.into_iter().min_by_key(|&n| ranges[n].0) else {
                break (shown, results);
            };
            unchecked.insert(first);
        };
        let mut per_range = Vec::new();
        for (n, r) in results.iter().enumerate() {
            if unchecked.contains(&n) {
                per_range.push(Found::Unchecked);
                continue;
            }
            let mut decls: Vec<Decl> = Vec::new();
            for l in r {
                for d in self.hierarchy(l)? {
                    if !decls.contains(&d) {
                        decls.push(d);
                    }
                }
            }
            let known = if decls.is_empty() { Known::Unknown } else { Known::Known };
            per_range.push(Found::Decls { decls, known });
        }
        let mut found = self.declared(file, &text, named, (&shown.overlay, &shown.events))?;
        for (i, w) in wanted.iter().enumerate() {
            found.insert((w.0, w.1.clone()), per_range[slot[i]].clone());
        }
        Ok(found)
    }

    /// The declarations of the top-level members of the type of the parameter at `start..end` of the overlay, from
    /// its inlay hint (the type as the checker prints it, linked).
    fn type_of_intersection(
        &self,
        file: &Path,
        overlay: &str,
        (start, end): (usize, usize),
    ) -> Result<Vec<Loc>, ServerError> {
        let at = position(overlay, end);
        let hints = self.server.inlay_hints(file, position(overlay, start), at)?;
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

    /// The declarations names refer to, asked on the version the server has (`shown`: the text with `events`
    /// inserted).
    fn declared(
        &mut self,
        file: &Path,
        text: &str,
        named: &[Item],
        (shown, events): (&str, &[(usize, String)]),
    ) -> Result<Findings, ServerError> {
        let mut found = HashMap::new();
        let mut asked: Vec<(usize, bool, Later<Vec<Loc>>)> = Vec::new();
        let mut at_of = Vec::new();
        for (n, v, s, e) in named {
            let expr = text.get(*s..*e).unwrap_or("");
            let name = last_word(expr, true).filter(|(i, _)| *i == 0 || expr[..*i].trim_end().ends_with('.'));
            let Some((i, w)) = name else {
                found.insert((*n, v.clone()), Found::Decls { decls: vec![], known: Known::Unknown });
                continue;
            };
            let at = s + i;
            // where the name is in the version shown: past every insert at or before it
            let shift: usize = events.iter().filter(|(off, _)| *off <= at).map(|(_, p)| p.len()).sum();
            if !asked.iter().any(|a| a.0 == at) {
                // a called name: the servers add the declaration of the signature it is called with after the
                // name's own declarations: what it is called with, left out
                let after = skip_trivia(shown, at + shift + w.len());
                let called = shown.as_bytes().get(after).is_some_and(|c| b"(<`".contains(c));
                asked.push((at, called, self.server.definition(file, position(shown, at + shift))));
            }
            at_of.push(((*n, v.clone()), at));
        }
        let mut answers: HashMap<usize, Found> = HashMap::new();
        for (at, called, later) in asked {
            let mut locs = later()?;
            if called && locs.len() > 1 {
                locs.pop();
            }
            let mut decls: Vec<Decl> = Vec::new();
            for l in locs {
                let f = path_of(&l.uri);
                let body = if same_file(&f, file) { Some(shown.to_owned()) } else { read_text(&f) };
                let Some(body) = body else { continue };
                let i = index_of(&body, l.pos);
                if in_import(&body, i) {
                    continue; // the server stopped at an import it could not resolve
                }
                let (package, module) = self.declared_in(&f);
                let d = Decl { package, module, name: name_at(&body, i).map(|a| a.name) };
                if !decls.contains(&d) {
                    decls.push(d);
                }
            }
            let known = if decls.is_empty() { Known::Unknown } else { Known::Known };
            answers.insert(at, Found::Decls { decls, known });
        }
        for (k, at) in at_of {
            if let Some(a) = answers.get(&at) {
                found.insert(k, a.clone());
            }
        }
        Ok(found)
    }

    /// Whether each name is a use of a deprecated declaration.
    fn deprecated(&mut self, file: &Path, items: &[Item]) -> Result<Findings, ServerError> {
        let text = self.sync(file)?;
        let ranges: Vec<(usize, usize)> = self
            .server
            .deprecated_ranges(file)?
            .into_iter()
            .map(|(a, b)| (index_of(&text, a), index_of(&text, b)))
            .collect();
        let mut found = HashMap::new();
        for (n, v, s, e) in items {
            let (a, b) = (*s, *e);
            let mut deprecated = ranges.iter().any(|&(rs, re)| rs < b && a < re);
            if !deprecated && key_position(&text, a, b) && self.server.deprecated_at(file, position(&text, a))? {
                // a key that declares the property (an interface or type member) is not a use of it
                let defs = self.server.definition(file, position(&text, a))()?;
                deprecated = !defs.iter().any(|l| same_file(&path_of(&l.uri), file) && index_of(&text, l.pos) == a);
            }
            found.insert((*n, v.clone()), Found::Deprecated(deprecated));
        }
        Ok(found)
    }
}

/// The repository's files, relative, outside `node_modules` and hidden directories (at most
/// [`PRELOAD_WALK_MAX`]).
fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&rel)) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let path = rel.join(&name);
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(path),
                Ok(t) if t.is_file() => out.push(path.to_string_lossy().replace('\\', "/")),
                _ => {}
            }
            if out.len() >= PRELOAD_WALK_MAX {
                return out;
            }
        }
    }
    out
}

impl TypeServer for TypeScript {
    fn describe(&self) -> String {
        self.name.clone()
    }

    fn alive(&self) -> bool {
        self.server.conn.alive()
    }

    fn stop(&mut self) {
        self.server.conn.stop();
    }

    fn changed(&mut self, file: &Path) {
        if self.server.conn.is_open(file) {
            if file.exists() {
                let _ = self.sync(file);
            }
            return;
        }
        self.server.conn.changed_on_disk(file);
    }

    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError> {
        let mut by_file: Vec<(String, [Vec<Item>; 3])> = Vec::new();
        for (n, m) in matches.iter().enumerate() {
            for (var, question) in &m.questions {
                let Some(b) = m.bindings.get(var) else {
                    continue;
                };
                let i = by_file.iter().position(|f| f.0 == m.file).unwrap_or_else(|| {
                    by_file.push((m.file.clone(), Default::default()));
                    by_file.len() - 1
                });
                let k = match question.asks() {
                    Ask::Type => 0,
                    Ask::Declared => 1,
                    Ask::Deprecated => 2,
                };
                by_file[i].1[k].push((n, var.clone(), b.start, b.end));
            }
        }
        let mut found = HashMap::new();
        for (f, [types, declared, deprecated]) in by_file {
            let file = self.root.join(&f);
            if !types.is_empty() || !declared.is_empty() {
                found.extend(self.check_file(&file, &types, &declared)?);
            }
            if !deprecated.is_empty() {
                found.extend(self.deprecated(&file, &deprecated)?);
            }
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
            let base = match f.base.as_ref().and_then(|b| read_text(b)) {
                Some(b) => {
                    self.server.show(&path, &b);
                    self.server.diagnostics(&path, &f.path)?
                }
                None => vec![],
            };
            self.server.show(&path, &now);
            self.texts.insert(path.clone(), now);
            out.push(FileDiagnostics { path: f.path.clone(), now: self.server.diagnostics(&path, &f.path)?, base });
        }
        Ok(out)
    }

    /// A change's typecheck through the running server (06.130): the errors of the changed `files`, and those the
    /// change caused in the files that import them, followed transitively (at most [`IMPORTERS_MAX`]): an
    /// importer's errors with the changed files as they are, less those it has with them as they were (`base`; a
    /// file the change created is empty then). Declined when the server cannot settle it, and `tsc` decides:
    /// TypeScript 7's server (no file references), a global declaration in a changed file (it reaches files that
    /// do not import it), too many importers.
    fn check(&mut self, files: &[DiagFile]) -> Result<Vec<Diagnostic>, ServerError> {
        let global = |t: &str| t.contains("declare global") || t.contains("declare module");
        let mut changed: Vec<(PathBuf, String, String)> = Vec::new();
        for f in files {
            let path = self.root.join(&f.path);
            let now = read_text(&path).ok_or_else(|| failed(format!("cannot read {}", f.path)))?;
            let base = f.base.as_ref().and_then(|b| read_text(b)).unwrap_or_default();
            if f.path.ends_with(".d.ts") || global(&now) || global(&base) {
                return Err(ServerError::Declined(format!("skips the change: {} declares globals", f.path)));
            }
            changed.push((path, f.path.clone(), base));
        }
        for (path, _, _) in &changed {
            self.sync(path)?;
        }
        // the importers, transitively, inside the repository and outside its dependencies
        let mut seen: BTreeSet<PathBuf> = changed.iter().map(|(p, _, _)| p.clone()).collect();
        let mut queue: Vec<PathBuf> = seen.iter().cloned().collect();
        let mut importers: Vec<(PathBuf, String)> = Vec::new();
        while let Some(p) = queue.pop() {
            let refs = self
                .server
                .file_references(&p)
                .ok_or_else(|| ServerError::Declined("gives no file references".to_owned()))??;
            for r in refs {
                let Ok(rel) = r.strip_prefix(&self.root) else {
                    continue;
                };
                let rel = rel.to_string_lossy().into_owned();
                if rel.split('/').any(|c| c == "node_modules") || !seen.insert(r.clone()) {
                    continue;
                }
                if importers.len() == IMPORTERS_MAX {
                    return Err(ServerError::Declined(format!(
                        "skips the change: more than {IMPORTERS_MAX} importers"
                    )));
                }
                importers.push((r.clone(), rel));
                queue.push(r);
            }
        }
        let errors = |d: Vec<Diagnostic>| d.into_iter().filter(|d| d.severity == DiagSeverity::Error);
        let mut out = Vec::new();
        for (path, rel, _) in &changed {
            out.extend(errors(self.server.diagnostics(path, rel)?));
        }
        let mut now_importers = Vec::new();
        for (path, rel) in &importers {
            self.sync(path)?;
            now_importers.extend(errors(self.server.diagnostics(path, rel)?));
        }
        if now_importers.is_empty() {
            return Ok(out);
        }
        // the importers with the changed files as they were, then as they are again
        for (path, _, base) in &changed {
            self.server.show(path, base);
        }
        let mut before = BTreeSet::new();
        let mut result = Ok(());
        for (path, rel) in &importers {
            match self.server.diagnostics(path, rel) {
                Ok(d) => before.extend(errors(d).map(|d| key(&d))),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        for (path, _, _) in &changed {
            let now = self.texts.get(path).cloned().unwrap_or_default();
            self.server.show(path, &now);
        }
        result?;
        out.extend(now_importers.into_iter().filter(|d| !before.contains(&key(d))));
        Ok(out)
    }

    fn module_separator(&self) -> char {
        '/'
    }

    /// One source file of each tsconfig project, so the server loads them early.
    fn preload(&self) -> Vec<PathBuf> {
        let files = walk(&self.root);
        let is_source = |f: &str| {
            [".ts", ".tsx", ".mts", ".cts"].iter().any(|e| f.ends_with(e))
                && ![".d.ts", ".d.mts", ".d.cts"].iter().any(|e| f.ends_with(e))
        };
        let sources: Vec<&String> = files.iter().filter(|f| is_source(f)).collect();
        let mut picked: Vec<PathBuf> = Vec::new();
        for t in files.iter().filter(|f| f.as_str() == "tsconfig.json" || f.ends_with("/tsconfig.json")) {
            let dir = t.strip_suffix("tsconfig.json").unwrap_or("");
            if let Some(s) = sources.iter().find(|s| s.starts_with(dir)) {
                let p = self.root.join(s.as_str());
                if !picked.contains(&p) {
                    picked.push(p);
                }
            }
        }
        picked
    }

    fn warm(&mut self, file: &Path) {
        if self.sync(file).is_ok() {
            let _ = self.server.type_definition(file, Pos::default())();
        }
    }
}

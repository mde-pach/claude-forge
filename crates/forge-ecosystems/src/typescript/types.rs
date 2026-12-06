//! The typescript pack's `type-service` code `typescript` (spec 06, "The type service"; resolution 116): what it
//! asks the project's own TypeScript, started through the SDK's language clients as the tool's `serve.types` entry
//! says (7 and later: the native compiler's language server, `protocol: lsp`; 5 and 6: tsserver,
//! `protocol: tsserver`). Its own: the two servers behind one [`TsProtocol`] (tsserver's wire and document sync
//! included), the declaration scanner ([`super::tsscan`]) for names, heritage and bindings, a declaration's package
//! and module from its file (`node_modules`, `@types`, TypeScript's lib files), and the deprecated diagnostics.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use forge_core::file_uri::{path_of, uri};
use forge_sdk::Ports;
use forge_sdk::types::{
    ConfigureInput, Configured, Decl, DiagSeverity, Diagnostic, Findings, Found, Incoming, Known, LanguageClients,
    LanguageConnection, ServerError, ServerLaunch, TypeServer, TypeServiceCode, Wire,
};
use serde_json::{Map, Value, json};

use super::tsscan::{alias_members, heritage, in_import, key_position, name_at, skip_trivia, top_level_names};
use crate::lsp::{
    Later, Loc, Locations, Lsp, Pos, Protocol, as_array, index_of, language_id, position, read_text, same_file,
    utf16_index,
};
use crate::type_server::{Item, Language, TypeService, overlay, push_new, slots};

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
    let section = &launch.section;
    // the server entry's `protocol`: `tsserver` (TypeScript 6 and older), else LSP
    let server: Box<dyn TsProtocol> = if section["protocol"] == "tsserver" {
        Box::new(TsServer::start(launch, clients)?)
    } else {
        // TypeScript's syntax errors are its diagnostics 1000–1999
        let syntax = |d: &Value| d["code"].as_i64().is_some_and(|c| (1000..2000).contains(&c));
        Box::new(Lsp::start(launch, clients, syntax)?)
    };
    let deprecated = section["deprecated"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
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
struct Hint {
    pos: Pos,
    parts: Vec<(String, Option<Loc>)>,
}

/// What the TypeScript service asks beyond what both languages ask, of either server.
trait TsProtocol: Protocol {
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

/// tsserver's wire: a JSON line per request (`seq`, `command`, `arguments`), framed answers keyed by
/// `request_seq`; it asks nothing of its client.
struct TsserverFraming;

impl Wire for TsserverFraming {
    fn lines(&self) -> bool {
        true
    }

    fn message(&self, id: i64, method: &str, params: Value, _: bool) -> Value {
        json!({"seq": id, "type": "request", "command": method, "arguments": params})
    }

    fn incoming(&self, msg: &Value) -> Incoming {
        let Some(id) = msg["request_seq"].as_i64().filter(|_| msg["type"] == "response") else {
            return Incoming::Other;
        };
        let answer = if msg["success"] == true {
            Ok(msg.get("body").cloned().unwrap_or(Value::Null))
        } else {
            Err(msg["message"].as_str().unwrap_or("failed").to_owned())
        };
        Incoming::Answer(id, answer)
    }
}

/// tsserver (TypeScript 5 and 6): positions are 1-based lines and offsets.
struct TsServer {
    conn: Box<dyn LanguageConnection>,
    name: String,
    root: PathBuf,
    languages: Map<String, Value>,
    /// What it was last shown, by file: its next change is the span that differs.
    shown: HashMap<PathBuf, String>,
}

fn ts_pos(p: &Value) -> Pos {
    let n = |k: &str| u32::try_from(p[k].as_u64().unwrap_or(1).saturating_sub(1)).unwrap_or(u32::MAX);
    Pos { line: n("line"), character: n("offset") }
}

fn ts_at(file: &Path, pos: Pos) -> Value {
    json!({"file": file, "line": pos.line + 1, "offset": pos.character + 1})
}

fn ts_loc(span: &Value) -> Option<Loc> {
    Some(Loc { uri: uri(Path::new(span["file"].as_str()?)), pos: ts_pos(&span["start"]) })
}

impl TsServer {
    /// Starts tsserver, configured with the entry's `configure`; it is named with the version it says.
    fn start(launch: &ServerLaunch, clients: &dyn LanguageClients) -> Result<TsServer, ServerError> {
        let section = &launch.section;
        let mut name = section["name"].as_str().unwrap_or_default().split(' ').next().unwrap_or("").to_owned();
        let did_not_start = |e: ServerError| ServerError::Failed(format!("{name} did not start: {e}"));
        let conn = clients.start(launch, Box::new(TsserverFraming)).map_err(did_not_start)?;
        let configure = section.get("configure").cloned().unwrap_or_else(|| json!({}));
        conn.request("configure", configure).wait().map_err(did_not_start)?;
        if let Ok(status) = conn.request("status", json!({})).wait()
            && let Some(v) = status["version"].as_str()
        {
            name = format!("{name} {v}");
        }
        let languages = section["languages"].as_object().cloned().unwrap_or_default();
        Ok(TsServer { conn, name, root: launch.root.clone(), languages, shown: HashMap::new() })
    }

    fn ask(&self, command: &str, args: Value) -> Result<Value, ServerError> {
        self.conn.request(command, args).wait()
    }
}

/// tsserver's 1-based line and UTF-16 offset of byte `index` of `text`.
fn line_offset(text: &str, index: usize) -> Value {
    let p = position(text, index);
    json!({"line": p.line + 1, "offset": p.character + 1})
}

impl Protocol for TsServer {
    fn describe(&self) -> String {
        self.name.clone()
    }

    fn alive(&self) -> bool {
        self.conn.alive()
    }

    fn stop(&mut self) {
        self.conn.stop();
    }

    /// `open`, then `updateOpen` with the span that differs.
    fn show(&mut self, file: &Path, text: &str) {
        let name = file.to_string_lossy();
        match self.shown.get(file) {
            None => {
                let kind = language_id(&self.languages, file);
                let open =
                    json!({"file": name, "fileContent": text, "scriptKindName": kind, "projectRootPath": self.root});
                self.conn.notify("open", open);
            }
            Some(old) => {
                let (o, t) = (old.as_bytes(), text.as_bytes());
                let mut a = 0;
                while a < o.len() && a < t.len() && o[a] == t[a] {
                    a += 1;
                }
                while a > 0 && !(old.is_char_boundary(a) && text.is_char_boundary(a)) {
                    a -= 1;
                }
                let mut b = 0;
                while b < o.len() - a && b < t.len() - a && o[o.len() - 1 - b] == t[t.len() - 1 - b] {
                    b += 1;
                }
                while b > 0 && !(old.is_char_boundary(o.len() - b) && text.is_char_boundary(t.len() - b)) {
                    b -= 1;
                }
                let change = json!({"start": line_offset(old, a), "end": line_offset(old, o.len() - b),
                    "newText": &text[a..t.len() - b]});
                self.conn.notify("updateOpen", json!({"changedFiles": [{"fileName": name, "textChanges": [change]}]}));
            }
        }
        self.shown.insert(file.to_path_buf(), text.to_owned());
    }

    fn is_open(&self, file: &Path) -> bool {
        self.shown.contains_key(file)
    }

    /// Opened and closed, which makes it read the file again.
    fn changed_on_disk(&self, file: &Path) {
        if file.exists() {
            let name = file.to_string_lossy();
            self.conn.notify("open", json!({"file": name, "projectRootPath": self.root}));
            self.conn.notify("close", json!({"file": name}));
        }
    }

    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError> {
        let syn = self.conn.request("syntacticDiagnosticsSync", json!({"file": file}));
        let sem = self.conn.request("semanticDiagnosticsSync", json!({"file": file}));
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

    fn syntax_errors(&self, file: &Path) -> Later<Vec<Pos>> {
        let p = self.conn.request("syntacticDiagnosticsSync", json!({"file": file}));
        Box::new(move || Ok(as_array(&p.wait()?).iter().map(|d| ts_pos(&d["start"])).collect()))
    }

    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations {
        let p = self.conn.request(method, ts_at(file, pos));
        Box::new(move || Ok(as_array(&p.wait()?).iter().filter_map(ts_loc).map(|l| (l, false)).collect()))
    }
}

impl TsProtocol for TsServer {
    fn inlay_hints(&self, file: &Path, start: Pos, end: Pos) -> Result<Vec<Hint>, ServerError> {
        let text = self.shown.get(file).map_or("", String::as_str);
        let a = utf16_index(text, index_of(text, start));
        let b = utf16_index(text, index_of(text, end));
        let r = self.ask("provideInlayHints", json!({"file": file, "start": a, "length": b.saturating_sub(a)}))?;
        Ok(as_array(&r)
            .iter()
            .map(|h| {
                let parts = match h["displayParts"].as_array() {
                    Some(parts) => parts
                        .iter()
                        .map(|p| (p["text"].as_str().unwrap_or("").to_owned(), p.get("span").and_then(ts_loc)))
                        .collect(),
                    None => vec![(h["text"].as_str().unwrap_or("").to_owned(), None)],
                };
                Hint { pos: ts_pos(&h["position"]), parts }
            })
            .collect())
    }

    fn deprecated_ranges(&self, file: &Path, codes: &[i64]) -> Result<Vec<(Pos, Pos)>, ServerError> {
        let r = self.ask("suggestionDiagnosticsSync", json!({"file": file}))?;
        Ok(as_array(&r)
            .iter()
            .filter(|d| d["code"].as_i64().is_some_and(|c| codes.contains(&c)))
            .map(|d| (ts_pos(&d["start"]), ts_pos(&d["end"])))
            .collect())
    }

    fn deprecated_at(&self, file: &Path, pos: Pos) -> Result<bool, ServerError> {
        let r = self.ask("quickinfo", ts_at(file, pos))?;
        Ok(r["kindModifiers"].as_str().unwrap_or("").split(',').any(|m| m == "deprecated"))
    }

    /// tsserver follows a package's declaration maps to its shipped sources (`src/client.ts`), a file in none of
    /// its projects ("No Project") until it is opened.
    fn adopt(&mut self, file: &Path, text: &str) {
        if !self.is_open(file) {
            self.show(file, text);
        }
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
            // each range is the default of an arrow's parameter, `((__forge_t<n> = (<expr>)) => __forge_t<n>)()`
            let shown = overlay(
                &text,
                &ranges,
                |n| !unchecked.contains(&n),
                |n| (format!("((__forge_t{n} = ("), format!(")) => __forge_t{n})()")),
            );
            let anchor = |n: usize| shown.opens[n].map(|o| (o + 2, o + 2 + format!("__forge_t{n}").len()));
            // the server keeps this version until the file changes: the wrapping binds no name, so what other
            // files see of this one is unchanged
            s.show(file, &shown.text);
            let overlay = &shown.text;
            let waits: Vec<Option<Locations>> = (0..ranges.len())
                .map(|n| anchor(n).map(|(a, _)| s.server.locations("typeDefinition", file, position(overlay, a + 1))))
                .collect();
            let mut results: Vec<Vec<Loc>> = Vec::new();
            for w in waits {
                results.push(match w {
                    Some(w) => w()?.into_iter().map(|l| l.0).collect(),
                    None => Vec::new(),
                });
            }
            let mut unknown = Vec::new();
            for (n, r) in results.iter_mut().enumerate() {
                if !r.is_empty() || unchecked.contains(&n) {
                    continue;
                }
                if let Some(a) = anchor(n) {
                    *r = type_of_intersection(s, file, overlay, a)?;
                }
                if r.is_empty() {
                    unknown.push(n);
                }
            }
            // a binding the parser rejects: a syntax error in the code it inserts
            let errors: Vec<usize> = if unknown.is_empty() {
                Vec::new()
            } else {
                s.server.syntax_errors(file)()?.into_iter().map(|p| index_of(overlay, p)).collect()
            };
            let inserted = |n: usize| -> Option<[(usize, usize); 2]> {
                let (open, close) = (shown.opens[n]?, shown.closes[n]?);
                Some([
                    (open, open + format!("((__forge_t{n} = (").len()),
                    (close, close + format!(")) => __forge_t{n})()").len()),
                ])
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
                for d in hierarchy(s, l)? {
                    push_new(&mut decls, d);
                }
            }
            let known = if decls.is_empty() { Known::Unknown } else { Known::Known };
            per_range.push(Found::Decls { decls, known });
        }
        let mut found = s.declared(file, &text, named, (&shown.text, &shown.events))?;
        for (i, w) in wanted.iter().enumerate() {
            found.insert((w.0, w.1.clone()), per_range[slot[i]].clone());
        }
        Ok(found)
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

/// [package, module] of a declaration file.
fn declared_in(root: &Path, file: &Path) -> (Option<String>, Option<String>) {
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
        return match real.strip_prefix(root) {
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
fn hierarchy(s: &mut TypeService<TypeScript>, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
    if let Some(c) = s.cached(loc) {
        return Ok(c);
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
        let (package, module) = declared_in(&s.root, &file);
        let Some(text) = read_text(&file) else {
            continue;
        };
        let Some(at) = name_at(&text, index_of(&text, l.pos)) else {
            continue;
        };
        push_new(&mut out, Decl { package, module, name: Some(at.name.clone()) });
        let bases = match at.end {
            None => Vec::new(),
            Some(e) if at.alias => alias_members(&text, e),
            Some(e) => heritage(&text, e),
        };
        if !bases.is_empty() {
            s.server.adopt(&file, &text);
        }
        let defs: Vec<_> = bases.iter().map(|b| s.server.locations("definition", &file, position(&text, *b))).collect();
        for d in defs {
            todo.extend(d()?.into_iter().map(|l| l.0));
        }
    }
    s.remember(loc, &out);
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

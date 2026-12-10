//! What the `type-service` code of both packs shares: LSP positions (0-based lines, UTF-16 columns) against byte
//! offsets of UTF-8 text, `file://` URIs, identifiers, an LSP diagnostic in the SDK's terms, the [`Protocol`] a
//! type service asks its server through, and [`Lsp`], that protocol over a language server.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::file_uri::{path_of, uri};
use forge_sdk::types::{
    DiagSeverity, Diagnostic, JsonRpc, LanguageClients, LanguageConnection, Pending, ServedFile, ServerError,
    ServerLaunch, TypesServer,
};
use serde_json::{Value, json};

/// An answer to come.
pub(crate) type Later<T> = Box<dyn FnOnce() -> Result<T, ServerError>>;

/// The locations a request gives, each with whether it is the file itself (a module).
pub(crate) type Locations = Later<Vec<(Loc, bool)>>;

/// A type service's server, whatever its protocol: documents shown in memory, files changed on disk, and the
/// questions both languages ask, in LSP's positions.
pub(crate) trait Protocol: Send {
    /// Its name and version (`ty 0.0.86`).
    fn describe(&self) -> String;
    /// Whether it still runs.
    fn alive(&self) -> bool;
    /// Stops it.
    fn stop(&mut self);
    /// Makes it see `text` as the content of `file`, in memory only.
    fn show(&mut self, file: &Path, text: &str);
    /// Whether `file` was shown.
    fn is_open(&self, file: &Path) -> bool;
    /// A file it was not shown changed on disk, or went.
    fn changed_on_disk(&self, file: &Path);
    /// The errors and warnings of what it has for `file` (`rel`: its repository path).
    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError>;
    /// Where the syntax errors of what it has for `file` start.
    fn syntax_errors(&self, file: &Path) -> Later<Vec<Pos>>;
    /// The locations `method` (`typeDefinition`, `definition`) gives at `pos` of `file`, each with whether it is
    /// the file itself (a module).
    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations;
    /// Every file's diagnostics, with each of `overlay`'s files (absolute) read as its text, as they are on disk again
    /// after (06.155, 06.156).
    fn workspace_diagnostics(&mut self, overlay: &[(PathBuf, String)]) -> Result<Vec<ServedFile>, ServerError> {
        let _ = overlay;
        Err(ServerError::Failed(format!("{} does not answer workspace diagnostics", self.describe())))
    }
}

/// The language id of `path` by its extension, from a server entry's `languages` (`*`: any other).
pub(crate) fn language_id(server: &TypesServer, path: &Path) -> String {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    server.languages.get(ext).or_else(|| server.languages.get("*")).cloned().unwrap_or_default()
}

/// A language server, started as its entry says: initialized with its `capabilities`, its `configuration` answered
/// (`{settings}`: the settings the code configured), the documents it was shown kept with their versions.
pub(crate) struct Lsp {
    conn: Box<dyn LanguageConnection>,
    info: Value,
    name: String,
    server: TypesServer,
    /// The workspace folder's URI.
    root: String,
    versions: HashMap<String, i64>,
    /// Whether one of its diagnostics is a syntax error.
    syntax: fn(&Value) -> bool,
}

/// The placeholder of a `configuration` value that stands for the settings the code configured.
const SETTINGS: &str = "{settings}";

impl Lsp {
    /// Starts and initializes the server `launch` resolved; `syntax` tells its syntax errors.
    pub(crate) fn start(
        launch: &ServerLaunch,
        clients: &dyn LanguageClients,
        syntax: fn(&Value) -> bool,
    ) -> Result<Lsp, ServerError> {
        let server = &launch.server;
        let name = server.name.clone();
        let configuration = server
            .configuration
            .iter()
            .map(|(k, v)| (k.clone(), if v.as_str() == Some(SETTINGS) { launch.settings.clone() } else { v.clone() }))
            .collect();
        let wire = JsonRpc { configuration, root: launch.root.clone() };
        let root = uri(&launch.root);
        let params = json!({
            "processId": std::process::id(),
            "rootUri": root,
            "workspaceFolders": [wire.folder()],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "textDocument": server.capabilities.clone().unwrap_or_else(|| json!({})),
                "workspace": {"configuration": true, "workspaceFolders": true},
            },
        });
        let did_not_start = |e: ServerError| ServerError::Failed(format!("{name} did not start: {e}"));
        let conn = clients.start(launch, Box::new(wire)).map_err(did_not_start)?;
        let info = conn.request("initialize", params).wait().map_err(did_not_start)?;
        conn.notify("initialized", json!({}));
        Ok(Lsp { conn, info, name, server: server.clone(), root, versions: HashMap::new(), syntax })
    }

    /// Sends a request.
    pub(crate) fn request(&self, method: &str, params: Value) -> Pending {
        self.conn.request(method, params)
    }

    /// Its pull diagnostics of what it has for `file`.
    pub(crate) fn report(&self, file: &Path) -> Pending {
        self.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(file)}}))
    }

    /// A request at `pos` of `file`.
    pub(crate) fn at(&self, method: &str, file: &Path, pos: Pos) -> Pending {
        self.request(method, json!({"textDocument": {"uri": uri(file)}, "position": pos.json()}))
    }
}

impl Protocol for Lsp {
    fn describe(&self) -> String {
        let fallback = self.name.split(' ').next().unwrap_or("");
        let name = self.info["serverInfo"]["name"].as_str().unwrap_or(fallback);
        let version = self.info["serverInfo"]["version"].as_str().unwrap_or("").split(' ').next().unwrap_or("");
        format!("{name} {version}").trim().to_owned()
    }

    fn alive(&self) -> bool {
        self.conn.alive()
    }

    fn stop(&mut self) {
        if self.conn.alive() {
            let _ = self.request("shutdown", Value::Null);
            self.conn.notify("exit", Value::Null);
        }
        self.conn.stop();
    }

    fn show(&mut self, file: &Path, text: &str) {
        let u = uri(file);
        let v = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), v);
        if v == 1 {
            let language = language_id(&self.server, file);
            self.conn.notify(
                "textDocument/didOpen",
                json!({"textDocument": {"uri": u, "languageId": language, "version": v, "text": text}}),
            );
        } else {
            self.conn.notify(
                "textDocument/didChange",
                json!({"textDocument": {"uri": u, "version": v}, "contentChanges": [{"text": text}]}),
            );
        }
    }

    fn is_open(&self, file: &Path) -> bool {
        self.versions.contains_key(&uri(file))
    }

    fn workspace_diagnostics(&mut self, overlay: &[(PathBuf, String)]) -> Result<Vec<ServedFile>, ServerError> {
        let shown: Vec<(&PathBuf, bool)> = overlay
            .iter()
            .map(|(file, text)| {
                let was_open = self.is_open(file);
                self.show(file, text);
                (file, was_open)
            })
            .collect();
        // A server may hold the request while nothing changed from the results the client says it has (LSP 3.17
        // long-polling); one result it cannot have given, for the workspace folder, is always a change to report.
        let held = [json!({"uri": self.root, "value": "forge"})];
        let answer = self.request("workspace/diagnostic", json!({"previousResultIds": held})).wait();
        for (file, was_open) in shown {
            match read_text(file) {
                Some(text) if was_open => self.show(file, &text),
                _ => {
                    let u = uri(file);
                    self.versions.remove(&u);
                    self.conn.notify("textDocument/didClose", json!({"textDocument": {"uri": u}}));
                }
            }
        }
        let answer = answer?;
        Ok(as_array(&answer["items"])
            .iter()
            .filter_map(|item| {
                let path = path_of(item["uri"].as_str()?);
                Some(ServedFile { path, items: as_array(&item["items"]).to_vec() })
            })
            .collect())
    }

    fn changed_on_disk(&self, file: &Path) {
        let kind = if file.exists() { 2 } else { 3 };
        self.conn.notify("workspace/didChangeWatchedFiles", json!({"changes": [{"uri": uri(file), "type": kind}]}));
    }

    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError> {
        let r = self.report(file).wait()?;
        Ok(as_array(&r["items"])
            .iter()
            .filter(|d| d["severity"].as_u64().is_none_or(|s| s <= 2))
            .map(|d| diagnostic(rel, d))
            .collect())
    }

    fn syntax_errors(&self, file: &Path) -> Later<Vec<Pos>> {
        let (p, syntax) = (self.report(file), self.syntax);
        Box::new(move || {
            Ok(as_array(&p.wait()?["items"])
                .iter()
                .filter(|d| syntax(d))
                .filter_map(|d| Pos::from_json(&d["range"]["start"]))
                .collect())
        })
    }

    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations {
        let p = self.at(&format!("textDocument/{method}"), file, pos);
        Box::new(move || {
            Ok(as_array(&p.wait()?)
                .into_iter()
                .filter_map(|l| {
                    let u = l.get("targetUri").or_else(|| l.get("uri"))?.as_str()?.to_owned();
                    let rg =
                        l.get("targetSelectionRange").or_else(|| l.get("targetRange")).or_else(|| l.get("range"))?;
                    let pos = Pos::from_json(&rg["start"])?;
                    let whole = l.get("targetRange").or_else(|| l.get("range")).unwrap_or(&Value::Null);
                    let zero = json!({"line": 0, "character": 0});
                    Some((Loc { uri: u, pos }, whole["start"] == zero && whole["end"] == zero))
                })
                .collect())
        })
    }
}

/// An LSP position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Pos {
    /// The line, from 0.
    pub(crate) line: u32,
    /// The UTF-16 column, from 0.
    pub(crate) character: u32,
}

impl Pos {
    /// As LSP writes it.
    pub(crate) fn json(self) -> Value {
        json!({"line": self.line, "character": self.character})
    }

    /// As LSP wrote it.
    pub(crate) fn from_json(v: &Value) -> Option<Pos> {
        Some(Pos {
            line: u32::try_from(v.get("line")?.as_u64()?).ok()?,
            character: u32::try_from(v.get("character")?.as_u64()?).ok()?,
        })
    }
}

/// A declaration's location, as a server answers it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Loc {
    /// Its file's URI.
    pub(crate) uri: String,
    /// Where in it.
    pub(crate) pos: Pos,
}

/// The LSP position of byte offset `index` of `text`.
pub(crate) fn position(text: &str, index: usize) -> Pos {
    let index = floor_char(text, index.min(text.len()));
    let before = &text[..index];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let character: usize = text[start..index].chars().map(char::len_utf16).sum();
    Pos { line: u32::try_from(line).unwrap_or(u32::MAX), character: u32::try_from(character).unwrap_or(u32::MAX) }
}

/// The byte offset of an LSP position in `text` (clamped to its line).
pub(crate) fn index_of(text: &str, pos: Pos) -> usize {
    let mut i = 0;
    for _ in 0..pos.line {
        match text[i..].find('\n') {
            Some(n) => i += n + 1,
            None => return text.len(),
        }
    }
    let mut col = 0;
    for (j, c) in text[i..].char_indices() {
        if col >= pos.character as usize || c == '\n' {
            return i + j;
        }
        col += c.len_utf16();
    }
    text.len()
}

/// The UTF-16 offset (a JavaScript string index) of byte offset `index`.
pub(crate) fn utf16_index(text: &str, index: usize) -> usize {
    text[..floor_char(text, index.min(text.len()))].chars().map(char::len_utf16).sum()
}

/// The character boundary at or before `i`.
pub(crate) fn floor_char(text: &str, mut i: usize) -> usize {
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Whether `a` and `b` are the same file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

/// A file's text, lossily.
pub(crate) fn read_text(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Whether `b` may start an identifier (`$` too when `dollar`).
pub(crate) fn is_word_start(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || (dollar && b == b'$')
}

/// Whether `b` may be inside an identifier.
pub(crate) fn is_word(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || (dollar && b == b'$')
}

/// The identifier starting at `i`, if one does.
pub(crate) fn word_at_index(text: &str, i: usize, dollar: bool) -> Option<&str> {
    let b = text.as_bytes();
    if i >= b.len() || !is_word_start(b[i], dollar) {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() && is_word(b[j], dollar) {
        j += 1;
    }
    Some(&text[i..j])
}

/// The first identifier at or after `i` (start, word).
pub(crate) fn next_word(text: &str, mut i: usize, dollar: bool) -> Option<(usize, &str)> {
    let b = text.as_bytes();
    while i < b.len() {
        if is_word_start(b[i], dollar) && (i == 0 || !is_word(b[i - 1], dollar)) {
            return word_at_index(text, i, dollar).map(|w| (i, w));
        }
        i += 1;
    }
    None
}

/// The trailing identifier of `expr` (start, word).
pub(crate) fn last_word(expr: &str, dollar: bool) -> Option<(usize, &str)> {
    let b = expr.as_bytes();
    let mut s = b.len();
    while s > 0 && is_word(b[s - 1], dollar) {
        s -= 1;
    }
    while s < b.len() && !is_word_start(b[s], dollar) {
        s += 1;
    }
    (s < b.len()).then(|| (s, &expr[s..]))
}

/// A value as a list (`null`: none; one value: itself).
pub(crate) fn as_array(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

/// An LSP diagnostic of the file `path` (repository-relative).
pub(crate) fn diagnostic(path: &str, d: &Value) -> Diagnostic {
    let start = &d["range"]["start"];
    let severity = match d.get("severity").and_then(Value::as_u64) {
        Some(2) => DiagSeverity::Warning,
        Some(3 | 4) => DiagSeverity::Info,
        _ => DiagSeverity::Error,
    };
    let code = match d.get("code") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let message = d.get("message").and_then(Value::as_str).unwrap_or("").split('\n').collect::<Vec<_>>().join(" ");
    let at = |k: &str| u32::try_from(start[k].as_u64().unwrap_or(0)).unwrap_or(u32::MAX).saturating_add(1);
    Diagnostic { path: path.to_owned(), line: at("line"), column: at("character"), severity, code, message }
}

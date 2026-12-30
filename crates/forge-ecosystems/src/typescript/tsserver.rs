//! tsserver (TypeScript 5 and 6): its wire, its document sync and its answers, behind [`TsProtocol`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::file_uri::uri;
use forge_core::fs::read_lossy;
use forge_sdk::lsp::{language_id, list};
use forge_sdk::position::{Pos, utf16};
use forge_sdk::types::{
    DiagSeverity, Diagnostic, FileChange, Incoming, LanguageClients, LanguageConnection, RunningServer, ServerEntry,
    ServerError, ServerLaunch, Wire,
};
use serde_json::{Value, json};

use super::types::{Hint, TsProtocol};
use crate::lsp::{Later, Loc, Locations, Protocol};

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
            Err(json!({"message": msg["message"].as_str().unwrap_or("failed")}))
        };
        Incoming::Answer(id, answer)
    }
}

/// tsserver (TypeScript 5 and 6): positions are 1-based lines and offsets.
pub(super) struct TsServer {
    conn: Box<dyn LanguageConnection>,
    name: String,
    root: PathBuf,
    server: ServerEntry,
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
    /// Starts tsserver, configured with the entry's `configuration`; it is named with the version it says.
    pub(super) fn start(launch: &ServerLaunch, clients: &dyn LanguageClients) -> Result<TsServer, ServerError> {
        let server = &launch.server;
        let mut name = server.name.split(' ').next().unwrap_or("").to_owned();
        // why it did not start is said once, by the type service, which names the server
        let conn = clients.start(launch, Box::new(TsserverFraming))?;
        conn.request("configure", launch.settings.clone()).wait()?;
        if let Ok(status) = conn.request("status", json!({})).wait()
            && let Some(v) = status["version"].as_str()
        {
            name = format!("{name} {v}");
        }
        Ok(TsServer { conn, name, root: launch.root.clone(), server: server.clone(), shown: HashMap::new() })
    }

    fn ask(&self, command: &str, args: Value) -> Result<Value, ServerError> {
        self.conn.request(command, args).wait()
    }
}

/// tsserver's 1-based line and UTF-16 offset of byte `index` of `text`.
fn line_offset(text: &str, index: usize) -> Value {
    let p = Pos::of(text, index);
    json!({"line": p.line + 1, "offset": p.character + 1})
}

impl RunningServer for TsServer {
    fn describe(&self) -> String {
        self.name.clone()
    }

    fn alive(&self) -> bool {
        self.conn.alive()
    }

    fn stop(&mut self) {
        self.conn.stop();
    }

    /// One it was not shown is opened and closed, which makes it read the file again.
    fn changed(&mut self, changes: &[FileChange]) {
        for file in changes.iter().map(|c| &c.path) {
            if language_id(&self.server, (&self.root, file)).is_empty() {
                continue;
            }
            match (self.shown.contains_key(file), read_lossy(file)) {
                (true, Some(text)) if !self.shows(file, &text) => self.show(file, &text),
                (true, Some(_)) => {}
                (true, None) => {
                    self.shown.remove(file);
                    self.conn.notify("close", json!({"file": file}));
                }
                (false, _) => {
                    self.conn.notify("open", json!({"file": file, "projectRootPath": self.root}));
                    self.conn.notify("close", json!({"file": file}));
                }
            }
        }
    }
}

impl Protocol for TsServer {
    /// `open`, then `updateOpen` with the span that differs.
    fn show(&mut self, file: &Path, text: &str) {
        let name = file.to_string_lossy();
        match self.shown.get(file) {
            None => {
                let kind = match language_id(&self.server, (&self.root, file)) {
                    "typescript" => "TS",
                    "typescriptreact" => "TSX",
                    "javascriptreact" => "JSX",
                    _ => "JS",
                };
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

    fn shows(&self, file: &Path, text: &str) -> bool {
        self.shown.get(file).is_some_and(|t| t == text)
    }

    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError> {
        let syn = self.conn.request("syntacticDiagnosticsSync", json!({"file": file}));
        let sem = self.conn.request("semanticDiagnosticsSync", json!({"file": file}));
        let mut out = Vec::new();
        for d in list(&syn.wait()?).iter().chain(list(&sem.wait()?).iter()) {
            let p = ts_pos(&d["start"]);
            let severity = match d["category"].as_str() {
                Some("warning") => DiagSeverity::Warning,
                Some("message") => DiagSeverity::Info,
                Some("suggestion") => DiagSeverity::Hint,
                _ => DiagSeverity::Error,
            };
            out.push(Diagnostic {
                path: rel.to_owned(),
                line: p.line + 1,
                column: p.character + 1,
                severity,
                code: d["code"].as_i64().map(|c| c.to_string()),
                message: d["text"].as_str().unwrap_or_default().to_owned(),
            });
        }
        Ok(out)
    }

    fn syntax_errors(&self, file: &Path, _: fn(&Value) -> bool) -> Later<Vec<Pos>> {
        let p = self.conn.request("syntacticDiagnosticsSync", json!({"file": file}));
        Box::new(move || Ok(list(&p.wait()?).iter().map(|d| ts_pos(&d["start"])).collect()))
    }

    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations {
        let p = self.conn.request(method, ts_at(file, pos));
        Box::new(move || Ok(list(&p.wait()?).iter().filter_map(ts_loc).map(|l| (l, false)).collect()))
    }
}

impl TsProtocol for TsServer {
    fn inlay_hints(&self, file: &Path, start: Pos, end: Pos) -> Result<Vec<Hint>, ServerError> {
        let text = self.shown.get(file).map_or("", String::as_str);
        let a = utf16(&text[..start.index(text)]);
        let b = utf16(&text[..end.index(text)]);
        let r = self.ask("provideInlayHints", json!({"file": file, "start": a, "length": b.saturating_sub(a)}))?;
        Ok(list(&r)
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

    fn deprecated_ranges(&self, file: &Path) -> Result<Vec<(Pos, Pos)>, ServerError> {
        let r = self.ask("suggestionDiagnosticsSync", json!({"file": file}))?;
        Ok(list(&r)
            .iter()
            .filter(|d| !d["reportsDeprecated"].is_null())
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
        if !self.shown.contains_key(file) {
            self.show(file, text);
        }
    }
}

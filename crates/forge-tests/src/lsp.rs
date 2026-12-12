//! An LSP client of a Forge command (`forge serve lsp <language>`): framed requests and notifications on its
//! stdin, answers and notifications read from its stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{Value, json};

use crate::run::Forge;

/// A running LSP client's server side. Killed when dropped.
pub struct Lsp {
    child: Child,
    input: ChildStdin,
    messages: Receiver<Value>,
    next: i64,
    /// The notifications read so far.
    pub notices: Vec<Value>,
}

impl Forge<'_> {
    /// Starts the command as an LSP server for the test to speak to.
    pub fn lsp(self) -> Lsp {
        let (mut cmd, shown, _) = self.into_command();
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(output);
            while let Some(msg) = read(&mut r) {
                if tx.send(msg).is_err() {
                    return;
                }
            }
        });
        Lsp { child, input, messages, next: 0, notices: Vec::new() }
    }
}

fn read(r: &mut impl BufRead) -> Option<Value> {
    let mut len = 0;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

impl Lsp {
    fn send(&mut self, msg: &Value) {
        let body = msg.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("the server reads its stdin");
        self.input.flush().expect("the server reads its stdin");
    }

    /// Sends a notification.
    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Sends a request and waits up to `secs` for its answer (`result` or `error`), keeping the notifications that
    /// came first.
    #[track_caller]
    pub fn request(&mut self, method: &str, params: Value, secs: u64) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let msg = self
                .messages
                .recv_timeout(Duration::from_secs(secs))
                .unwrap_or_else(|_| panic!("no answer to {method} within {secs} s"));
            if msg.get("id") == Some(&json!(id)) && msg.get("method").is_none() {
                return msg;
            }
            if msg.get("id").is_none() {
                self.notices.push(msg);
            }
        }
    }

    /// The `initialize` handshake, with the project as the workspace: the server's answer.
    #[track_caller]
    pub fn initialize(&mut self, root: &std::path::Path) -> Value {
        let uri = format!("file://{}", root.display());
        let params = json!({"processId": null, "rootUri": uri, "capabilities": {},
            "workspaceFolders": [{"uri": uri, "name": "project"}]});
        let answer = self.request("initialize", params, 120);
        self.notify("initialized", json!({}));
        answer
    }
}

impl Drop for Lsp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

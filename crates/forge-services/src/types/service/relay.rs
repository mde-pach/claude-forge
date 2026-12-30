//! LSP clients relayed to an instance's server (06.133–06.137): an editor's or an MCP server's language client speaks to
//! the very server the unit's rules and code questions use, on this thread, so its questions wait while the service
//! shows that server a change's base (06.156).
//!
//! - A client's `initialize` starts the server when it does not run, and gets the server's `initialize`
//!   answer; its `initialized`, `shutdown`, `exit` and `$/cancelRequest` are not passed on (06.134).
//! - Its requests are sent as the service's own, each answer sent back with the client's id; the server's
//!   notifications go to every initialized client; its requests are answered by its settings (06.135).
//! - One text per open document, the server shown the whole text (06.136).
//! - A restarted server is shown the open documents again, and its notifications go to the clients (06.137).

use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use forge_core::file_uri::path_of;
use forge_sdk::lsp::Lsp;
use forge_sdk::types::{JsonRpc, ServerError};
use serde_json::{Value, json};

use super::Service;
use super::docs::Docs;
use crate::child::Framing;

/// Where a client's messages are written.
pub(super) type Out = Arc<Mutex<UnixStream>>;

struct Client {
    out: Out,
    ready: bool,
}

/// The relayed clients, and their documents.
#[derive(Default)]
pub(super) struct Relays {
    clients: BTreeMap<u64, Client>,
    docs: Docs,
}

impl Relays {
    /// Each document the clients have open: its URI and text.
    pub(super) fn open(&self) -> impl Iterator<Item = (&str, &str)> {
        self.docs.all()
    }
}

fn send(out: &Out, msg: &Value) -> bool {
    out.lock().is_ok_and(|mut o| Framing::Frame.write(&mut *o, &msg.to_string()).is_ok())
}

/// Hands `lsp`'s notifications to `out` until it is gone.
fn listen(lsp: &Lsp, out: Out) {
    lsp.listen(Box::new(move |method, params| {
        send(&out, &json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }));
}

impl Service<'_> {
    /// A client connected.
    pub(super) fn relay_open(&mut self, client: u64, out: Out) {
        self.relays.clients.insert(client, Client { out, ready: false });
    }

    /// A client left: the documents it alone had open are closed.
    pub(super) fn relay_gone(&mut self, client: u64) {
        let Some(gone) = self.relays.clients.remove(&client) else {
            return;
        };
        if let Ok(out) = gone.out.lock() {
            let _ = out.shutdown(std::net::Shutdown::Both);
        }
        let docs = &mut self.relays.docs;
        let closed: Vec<String> = docs.of(client).into_iter().filter(|uri| docs.release(client, uri)).collect();
        if let Some(lsp) = self.lsp() {
            closed.iter().for_each(|u| lsp.close(&path_of(u)));
        }
    }

    /// One message of a client's.
    pub(super) fn relay(&mut self, client: u64, msg: Value) {
        let Some(out) = self.relays.clients.get(&client).map(|c| c.out.clone()) else {
            return;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or_default().to_owned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match (method.as_str(), msg.get("id").cloned()) {
            ("initialize", Some(id)) => self.initialize(client, &out, &id),
            ("shutdown", Some(id)) => {
                send(&out, &json!({"jsonrpc": "2.0", "id": id, "result": null}));
            }
            // a client's answer to a server's request: the service answers those itself
            ("" | "initialized" | "exit" | "$/cancelRequest", _) => {}
            ("textDocument/didOpen", None) => {
                let opened = self.relays.docs.open(client, &msg);
                self.show(opened);
            }
            ("textDocument/didChange", None) => {
                let utf8 = self.running().is_some_and(|l| l.info()["capabilities"]["positionEncoding"] == "utf-8");
                let changed = self.relays.docs.change(&msg, utf8);
                self.show(changed);
            }
            ("textDocument/didClose", None) => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
                let last = self.relays.docs.release(client, uri);
                if let (true, Some(lsp)) = (last, self.running()) {
                    lsp.close(&path_of(uri));
                }
            }
            (_, Some(id)) => {
                let Some(lsp) = self.running() else {
                    send(&out, &JsonRpc::error(&id, "the language server is not running"));
                    return;
                };
                let pending = lsp.request(&method, params);
                std::thread::spawn(move || {
                    let answer = match pending.wait() {
                        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                        Err(ServerError::Refused { error, .. }) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
                        Err(e) => JsonRpc::error(&id, &e.to_string()),
                    };
                    send(&out, &answer);
                });
            }
            (_, None) => {
                if let Some(lsp) = self.running() {
                    lsp.notify(&method, params);
                }
            }
        }
    }

    /// A client's `initialize`: the server, started when it does not run; the client gets its answer, then
    /// its notifications.
    fn initialize(&mut self, client: u64, out: &Out, id: &Value) {
        let lsp = match self.server() {
            Ok(server) => server.relay(),
            Err(why) => {
                send(out, &JsonRpc::error(id, &why));
                return;
            }
        };
        let Some(lsp) = lsp else {
            send(out, &JsonRpc::error(id, &format!("the {} server does not speak LSP", self.config.server.tool)));
            return;
        };
        send(out, &json!({"jsonrpc": "2.0", "id": id, "result": lsp.info()}));
        listen(lsp, out.clone());
        if let Some(c) = self.relays.clients.get_mut(&client) {
            c.ready = true;
        }
    }

    /// The server, newly started: shown the clients' documents, its notifications sent to them (06.137).
    pub(super) fn relay_restarted(&mut self) {
        let outs: Vec<Out> = self.relays.clients.values().filter(|c| c.ready).map(|c| c.out.clone()).collect();
        let docs: Vec<(String, String)> = self.relays.docs.all().map(|(u, t)| (u.to_owned(), t.to_owned())).collect();
        let Some(lsp) = self.lsp() else {
            return;
        };
        for out in outs {
            listen(lsp, out);
        }
        for (uri, text) in docs {
            lsp.show(&path_of(&uri), &text);
        }
    }

    /// Whether a client is relayed to the server.
    pub(super) fn relayed(&self) -> bool {
        !self.relays.clients.is_empty()
    }

    /// Shows the server a document's text.
    fn show(&mut self, doc: Option<(String, String)>) {
        if let (Some((uri, text)), Some(lsp)) = (doc, self.running()) {
            lsp.show(&path_of(&uri), &text);
        }
    }

    /// The server's LSP connection, started (again) when it does not run, as its supervisor decides.
    fn running(&mut self) -> Option<&mut Lsp> {
        self.server().ok()?.relay()
    }

    /// The running server's LSP connection.
    fn lsp(&mut self) -> Option<&mut Lsp> {
        self.server.as_mut()?.relay()
    }
}

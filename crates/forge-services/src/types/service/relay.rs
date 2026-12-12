//! LSP clients relayed to a slot's server (06.133–06.137): an editor's or an MCP server's language client speaks to
//! the very server the unit's rules and code questions use, on this thread, so its questions wait while the service
//! shows that server a change's base (06.156).
//!
//! - A client's `initialize` starts the slot's server when it does not run, and gets the server's `initialize`
//!   answer; its `initialized`, `shutdown`, `exit` and `$/cancelRequest` are not passed on (06.134).
//! - Its requests are sent as the service's own, each answer sent back with the client's id; the server's
//!   notifications go to every initialized client; its requests are answered by the slot's settings (06.135).
//! - One text per open document, the server shown the whole text (06.136).
//! - A restarted server is shown the open documents again, and its notifications go to the clients (06.137).

use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};

use forge_core::file_uri::path_of;
use forge_sdk::lsp::Lsp;
use forge_sdk::types::JsonRpc;
use serde_json::{Value, json};

use super::Service;
use super::docs::Docs;
use crate::rpc::write_frame;

/// Where a client's messages are written.
pub(super) type Out = Arc<Mutex<UnixStream>>;

struct Client {
    slot: String,
    out: Out,
    ready: bool,
}

/// The relayed clients, and their documents by slot.
#[derive(Default)]
pub(super) struct Relays {
    clients: BTreeMap<u64, Client>,
    docs: BTreeMap<String, Docs>,
}

fn send(out: &Out, msg: &Value) -> bool {
    out.lock().is_ok_and(|mut o| write_frame(&mut *o, msg).is_ok())
}

/// Hands `lsp`'s notifications to `out` until it is gone.
fn listen(lsp: &Lsp, out: Out) {
    lsp.listen(Box::new(move |method, params| {
        send(&out, &json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }));
}

impl Service<'_> {
    /// A client connected for `slot`.
    pub(super) fn relay_open(&mut self, client: u64, slot: String, out: Out) {
        self.relays.clients.insert(client, Client { slot, out, ready: false });
    }

    /// A client left: the documents it alone had open are closed.
    pub(super) fn relay_gone(&mut self, client: u64) {
        let Some(gone) = self.relays.clients.remove(&client) else {
            return;
        };
        if let Ok(out) = gone.out.lock() {
            let _ = out.shutdown(std::net::Shutdown::Both);
        }
        let docs = self.relays.docs.entry(gone.slot.clone()).or_default();
        let closed: Vec<String> = docs.of(client).into_iter().filter(|uri| docs.release(client, uri)).collect();
        if let Some(lsp) = self.lsp_of(&gone.slot) {
            closed.iter().for_each(|u| lsp.close(&path_of(u)));
        }
    }

    /// One message of a client's.
    pub(super) fn relay(&mut self, client: u64, msg: Value) {
        let Some(Client { slot, out, .. }) = self.relays.clients.get(&client) else {
            return;
        };
        let (slot, out) = (slot.clone(), out.clone());
        let method = msg.get("method").and_then(Value::as_str).unwrap_or_default().to_owned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match (method.as_str(), msg.get("id").cloned()) {
            ("initialize", Some(id)) => self.initialize(client, &slot, &out, &id),
            ("shutdown", Some(id)) => {
                send(&out, &json!({"jsonrpc": "2.0", "id": id, "result": null}));
            }
            // a client's answer to a server's request: the service answers those itself
            ("" | "initialized" | "exit" | "$/cancelRequest", _) => {}
            ("textDocument/didOpen", None) => {
                let opened = self.relays.docs.entry(slot.clone()).or_default().open(client, &msg);
                self.show(&slot, opened);
            }
            ("textDocument/didChange", None) => {
                let utf8 = self.running(&slot).is_some_and(|l| l.info()["capabilities"]["positionEncoding"] == "utf-8");
                let changed = self.relays.docs.entry(slot.clone()).or_default().change(&msg, utf8);
                self.show(&slot, changed);
            }
            ("textDocument/didClose", None) => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();
                let last = self.relays.docs.entry(slot.clone()).or_default().release(client, uri);
                if let (true, Some(lsp)) = (last, self.running(&slot)) {
                    lsp.close(&path_of(uri));
                }
            }
            (_, Some(id)) => {
                let Some(lsp) = self.running(&slot) else {
                    send(&out, &JsonRpc::error(&id, "the language server is not running"));
                    return;
                };
                let pending = lsp.request(&method, params);
                std::thread::spawn(move || {
                    let answer = match pending.wait() {
                        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                        Err(e) => JsonRpc::error(&id, &e.to_string()),
                    };
                    send(&out, &answer);
                });
            }
            (_, None) => {
                if let Some(lsp) = self.running(&slot) {
                    lsp.notify(&method, params);
                }
            }
        }
    }

    /// A client's `initialize`: the slot's server, started when it does not run; the client gets its answer, then
    /// its notifications.
    fn initialize(&mut self, client: u64, slot: &str, out: &Out, id: &Value) {
        let lsp = match self.server(slot) {
            Ok(server) => server.relay(),
            Err(why) => {
                send(out, &JsonRpc::error(id, &why));
                return;
            }
        };
        let Some(lsp) = lsp else {
            send(out, &JsonRpc::error(id, &format!("the {slot} server does not speak LSP")));
            return;
        };
        send(out, &json!({"jsonrpc": "2.0", "id": id, "result": lsp.info()}));
        listen(lsp, out.clone());
        if let Some(c) = self.relays.clients.get_mut(&client) {
            c.ready = true;
        }
    }

    /// The slot's server, newly started: shown the clients' documents, its notifications sent to them (06.137).
    pub(super) fn relay_restarted(&mut self, slot: &str) {
        let outs: Vec<Out> =
            self.relays.clients.values().filter(|c| c.ready && c.slot == slot).map(|c| c.out.clone()).collect();
        let docs: Vec<(String, String)> = self
            .relays
            .docs
            .get(slot)
            .map(|d| d.all().map(|(u, t)| (u.to_owned(), t.to_owned())).collect())
            .unwrap_or_default();
        let Some(lsp) = self.lsp_of(slot) else {
            return;
        };
        for out in outs {
            listen(lsp, out);
        }
        for (uri, text) in docs {
            lsp.show(&path_of(&uri), &text);
        }
    }

    /// Whether a client is relayed to `slot`.
    pub(super) fn relayed(&self, slot: &str) -> bool {
        self.relays.clients.values().any(|c| c.slot == slot)
    }

    /// Shows the slot's server a document's text.
    fn show(&mut self, slot: &str, doc: Option<(String, String)>) {
        if let (Some((uri, text)), Some(lsp)) = (doc, self.running(slot)) {
            lsp.show(&path_of(&uri), &text);
        }
    }

    /// The slot's server's LSP connection, started (again) when it does not run, as its supervisor decides.
    fn running(&mut self, slot: &str) -> Option<&mut Lsp> {
        self.server(slot).ok()?.relay()
    }

    /// The slot's running server's LSP connection.
    fn lsp_of(&mut self, slot: &str) -> Option<&mut Lsp> {
        self.slots.get_mut(slot)?.server.as_mut()?.relay()
    }
}

//! The hub's one copy of each open document (06.136): open on the server while any client has it open, each
//! change applied and sent whole. Each method gives the message the server is sent, if any.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

struct Doc {
    text: String,
    version: i64,
    language: String,
    clients: BTreeSet<u64>,
}

/// The open documents, by URI.
#[derive(Default)]
pub(super) struct Docs(BTreeMap<String, Doc>);

impl Docs {
    /// A client's `didOpen`: the document opened, or its new text when another client has it open.
    pub(super) fn open(&mut self, client: u64, msg: &Value) -> Option<Value> {
        let td = &msg["params"]["textDocument"];
        let uri = td["uri"].as_str()?.to_owned();
        let text = td["text"].as_str().unwrap_or_default().to_owned();
        let language = td["languageId"].as_str().unwrap_or_default().to_owned();
        let Some(doc) = self.0.get_mut(&uri) else {
            let doc = Doc { text, version: 1, language, clients: BTreeSet::from([client]) };
            let open = doc.opened(&uri);
            self.0.insert(uri, doc);
            return Some(open);
        };
        doc.clients.insert(client);
        if doc.text == text {
            return None;
        }
        doc.text = text;
        doc.version += 1;
        Some(doc.changed(&uri))
    }

    /// A client's `didChange`, applied: the whole new text.
    pub(super) fn change(&mut self, msg: &Value, utf8: bool) -> Option<Value> {
        let uri = msg["params"]["textDocument"]["uri"].as_str()?;
        let doc = self.0.get_mut(uri)?;
        for change in msg["params"]["contentChanges"].as_array().into_iter().flatten() {
            doc.apply(change, utf8);
        }
        doc.version += 1;
        Some(doc.changed(uri))
    }

    /// `client` no longer has `uri` open: the server's copy closes with its last client.
    pub(super) fn release(&mut self, client: u64, uri: &str) -> Option<Value> {
        let doc = self.0.get_mut(uri)?;
        doc.clients.remove(&client);
        if !doc.clients.is_empty() {
            return None;
        }
        self.0.remove(uri);
        Some(json!({"jsonrpc": "2.0", "method": "textDocument/didClose", "params": {"textDocument": {"uri": uri}}}))
    }

    /// The documents `client` has open.
    pub(super) fn of(&self, client: u64) -> Vec<String> {
        self.0.iter().filter(|(_, d)| d.clients.contains(&client)).map(|(u, _)| u.clone()).collect()
    }

    /// Every document's `didOpen`, for a restarted server.
    pub(super) fn opens(&self) -> Vec<Value> {
        self.0.iter().map(|(uri, d)| d.opened(uri)).collect()
    }
}

impl Doc {
    fn opened(&self, uri: &str) -> Value {
        json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
            "textDocument": {"uri": uri, "languageId": self.language, "version": self.version, "text": self.text}}})
    }

    fn changed(&self, uri: &str) -> Value {
        json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": self.version}, "contentChanges": [{"text": self.text}]}})
    }

    /// One content change: a range replaced, or the whole text.
    fn apply(&mut self, change: &Value, utf8: bool) {
        let Some(text) = change["text"].as_str() else {
            return;
        };
        let Some(range) = change.get("range") else {
            text.clone_into(&mut self.text);
            return;
        };
        let start = offset(&self.text, &range["start"], utf8);
        let end = offset(&self.text, &range["end"], utf8);
        if start <= end {
            self.text.replace_range(start..end, text);
        }
    }
}

/// The byte offset of an LSP position (`line`, `character` in UTF-16 code units, or bytes when the server chose
/// UTF-8), clamped to the text.
fn offset(text: &str, pos: &Value, utf8: bool) -> usize {
    let line = pos["line"].as_u64().and_then(|l| usize::try_from(l).ok()).unwrap_or(0);
    let character = pos["character"].as_u64().and_then(|c| usize::try_from(c).ok()).unwrap_or(0);
    let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let line_text = &text[start..end];
    if utf8 {
        let mut c = character.min(line_text.len());
        while !line_text.is_char_boundary(c) {
            c -= 1;
        }
        return start + c;
    }
    let mut units = 0;
    for (i, ch) in line_text.char_indices() {
        if units >= character {
            return start + i;
        }
        units += ch.len_utf16();
    }
    end
}

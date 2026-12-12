//! The documents relayed clients have open (06.136): one text per document, open while any client has it open,
//! each change applied to it; the server is shown the whole text.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

struct Doc {
    text: String,
    clients: BTreeSet<u64>,
}

/// The open documents of one slot's clients, by URI.
#[derive(Default)]
pub(super) struct Docs(BTreeMap<String, Doc>);

impl Docs {
    /// A client's `didOpen`: the document's URI and text.
    pub(super) fn open(&mut self, client: u64, msg: &Value) -> Option<(String, String)> {
        let td = &msg["params"]["textDocument"];
        let uri = td["uri"].as_str()?.to_owned();
        let text = td["text"].as_str().unwrap_or_default().to_owned();
        let doc = self.0.entry(uri.clone()).or_insert_with(|| Doc { text: String::new(), clients: BTreeSet::new() });
        doc.clients.insert(client);
        doc.text.clone_from(&text);
        Some((uri, text))
    }

    /// A client's `didChange`, applied: the document's URI and whole new text.
    pub(super) fn change(&mut self, msg: &Value, utf8: bool) -> Option<(String, String)> {
        let uri = msg["params"]["textDocument"]["uri"].as_str()?;
        let doc = self.0.get_mut(uri)?;
        for change in msg["params"]["contentChanges"].as_array().into_iter().flatten() {
            doc.apply(change, utf8);
        }
        Some((uri.to_owned(), doc.text.clone()))
    }

    /// `client` no longer has `uri` open: whether that was its last client.
    pub(super) fn release(&mut self, client: u64, uri: &str) -> bool {
        let Some(doc) = self.0.get_mut(uri) else {
            return false;
        };
        doc.clients.remove(&client);
        if !doc.clients.is_empty() {
            return false;
        }
        self.0.remove(uri);
        true
    }

    /// The documents `client` has open.
    pub(super) fn of(&self, client: u64) -> Vec<String> {
        self.0.iter().filter(|(_, d)| d.clients.contains(&client)).map(|(u, _)| u.clone()).collect()
    }

    /// Every document, with its text: what a restarted server is shown again (06.137).
    pub(super) fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(u, d)| (u.as_str(), d.text.as_str()))
    }
}

impl Doc {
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

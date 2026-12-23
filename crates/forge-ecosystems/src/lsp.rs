//! What the `type-service` code of both packs shares: identifiers, a declaration's location, the [`Protocol`] a type
//! service asks its server through, and that protocol over a language server ([`Lsp`]).

use std::path::Path;

use forge_core::file_uri::uri;
use forge_sdk::lsp::{Lsp, diagnostic, list};
use forge_sdk::position::Pos;
use forge_sdk::types::{Diagnostic, Pending, RunningServer, ServerError};
use serde_json::{Value, json};

/// An answer to come.
pub(crate) type Later<T> = Box<dyn FnOnce() -> Result<T, ServerError>>;

/// The locations a request gives, each with whether it is the file itself (a module).
pub(crate) type Locations = Later<Vec<(Loc, bool)>>;

/// A type service's server, whatever its protocol: documents shown in memory and the questions both languages ask,
/// in LSP's positions.
pub(crate) trait Protocol: RunningServer {
    /// Makes it see `text` as the content of `file`, in memory only.
    fn show(&mut self, file: &Path, text: &str);
    /// Whether what it has for `file` is `text`, shown to it.
    fn shows(&self, file: &Path, text: &str) -> bool;
    /// The diagnostics of what it has for `file` (`rel`: its repository path).
    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError>;
    /// Where the syntax errors of what it has for `file` start; `syntax` tells an LSP server's.
    fn syntax_errors(&self, file: &Path, syntax: fn(&Value) -> bool) -> Later<Vec<Pos>>;
    /// The locations `method` (`typeDefinition`, `definition`) gives at `pos` of `file`, each with whether it is
    /// the file itself (a module).
    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations;
}

/// `lsp`'s pull diagnostics of what it has for `file`.
pub(crate) fn report(lsp: &Lsp, file: &Path) -> Pending {
    lsp.request("textDocument/diagnostic", json!({"textDocument": {"uri": uri(file)}}))
}

/// A request to `lsp` at `pos` of `file`.
pub(crate) fn ask_at(lsp: &Lsp, method: &str, file: &Path, pos: Pos) -> Pending {
    lsp.request(method, json!({"textDocument": {"uri": uri(file)}, "position": pos.json()}))
}

impl Protocol for Lsp {
    fn show(&mut self, file: &Path, text: &str) {
        Lsp::show(self, file, text);
    }

    fn shows(&self, file: &Path, text: &str) -> bool {
        Lsp::shows(self, file, text)
    }

    fn diagnostics(&self, file: &Path, rel: &str) -> Result<Vec<Diagnostic>, ServerError> {
        Ok(list(&report(self, file).wait()?["items"]).iter().map(|d| diagnostic(rel, d)).collect())
    }

    fn syntax_errors(&self, file: &Path, syntax: fn(&Value) -> bool) -> Later<Vec<Pos>> {
        let p = report(self, file);
        Box::new(move || {
            Ok(list(&p.wait()?["items"])
                .iter()
                .filter(|d| syntax(d))
                .filter_map(|d| Pos::from_json(&d["range"]["start"]))
                .collect())
        })
    }

    fn locations(&self, method: &str, file: &Path, pos: Pos) -> Locations {
        let p = ask_at(self, &format!("textDocument/{method}"), file, pos);
        Box::new(move || {
            Ok(list(&p.wait()?)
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

/// A declaration's location, as a server answers it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Loc {
    /// Its file's URI.
    pub(crate) uri: String,
    /// Where in it.
    pub(crate) pos: Pos,
}

/// Whether `a` and `b` are the same file.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

/// Whether `b` may start an identifier (`$` too when `dollar`): a letter of any alphabet, whose bytes are not ASCII.
pub(crate) fn is_word_start(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphabetic() || !b.is_ascii() || b == b'_' || (dollar && b == b'$')
}

/// Whether `b` may be inside an identifier.
pub(crate) fn is_word(b: u8, dollar: bool) -> bool {
    b.is_ascii_alphanumeric() || !b.is_ascii() || b == b'_' || (dollar && b == b'$')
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

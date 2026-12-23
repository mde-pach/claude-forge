//! What the `type-service` code of both packs shares: identifiers, a declaration's location, the [`Protocol`] a type
//! service asks its server through, and that protocol over a language server ([`Lsp`]).

use std::path::Path;

use forge_core::file_uri::uri;
use forge_core::text::{Dollar, is_word, is_word_start};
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

/// The identifier starting at `i`, if one does.
pub(crate) fn word_at_index(text: &str, i: usize, dollar: Dollar) -> Option<&str> {
    let rest = text.get(i..).filter(|r| r.starts_with(|c| is_word_start(c, dollar)))?;
    Some(&rest[..rest.find(|c| !is_word(c, dollar)).unwrap_or(rest.len())])
}

/// The first identifier at or after `i` (start, word).
pub(crate) fn next_word(text: &str, i: usize, dollar: Dollar) -> Option<(usize, &str)> {
    let starts = |at: &usize| !text[..*at].ends_with(|c| is_word(c, dollar));
    let mut at = text.get(i..)?.char_indices().filter(|(_, c)| is_word_start(*c, dollar)).map(|(n, _)| i + n);
    let at = at.find(starts)?;
    word_at_index(text, at, dollar).map(|w| (at, w))
}

/// The trailing identifier of `expr` (start, word).
pub(crate) fn last_word(expr: &str, dollar: Dollar) -> Option<(usize, &str)> {
    let start = expr.trim_end_matches(|c| is_word(c, dollar)).len();
    let at = start + expr[start..].find(|c| is_word_start(c, dollar))?;
    Some((at, &expr[at..]))
}

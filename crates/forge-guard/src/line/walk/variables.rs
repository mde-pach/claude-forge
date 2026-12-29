//! The variables a word holds, replaced by the values the line gives them or its start does.

use super::Walker;
use crate::line::{Dir, Word};

impl Walker<'_> {
    /// The text of `w` read in `dir`, the variables known replaced.
    pub(super) fn expanded(&self, w: &Word, dir: &Dir) -> String {
        if w.dynamic { self.value(&w.text, dir) } else { w.text.clone() }
    }

    /// `text` with the variables whose value is known: those the line set, `PWD`, and those of the line's start.
    pub(super) fn value(&self, text: &str, dir: &Dir) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let braced = rest.strip_prefix("${").and_then(|r| r.split_once('}'));
            let (name, after) = braced.unwrap_or_else(|| {
                let bare = &rest[1..];
                bare.split_at(bare.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(bare.len()))
            });
            if let Some(value) = self.variable(name, dir) {
                out.push_str(&value);
                rest = after;
            } else {
                out.push('$');
                rest = &rest[1..];
            }
        }
        out + rest
    }

    fn variable(&self, name: &str, dir: &Dir) -> Option<String> {
        let start = &self.start.variables;
        let of_start = || start.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone());
        match self.out.variable(name) {
            Some(value) => Some(value.to_owned()),
            None if name == "PWD" => dir.known().map(|d| d.display().to_string()),
            None => of_start(),
        }
    }
}

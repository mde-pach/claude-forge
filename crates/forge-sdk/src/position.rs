//! A position in a text as the Language Server Protocol counts it, against byte offsets of UTF-8 text.

use forge_core::text::floor_char;
use serde_json::{Value, json};

/// A position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pos {
    /// The line, from 0.
    pub line: u32,
    /// The column in the line, from 0.
    pub character: u32,
}

impl Pos {
    /// As LSP writes it.
    pub fn json(self) -> Value {
        json!({"line": self.line, "character": self.character})
    }

    /// As LSP wrote it.
    pub fn from_json(v: &Value) -> Option<Pos> {
        let n = |k: &str| u32::try_from(v.get(k)?.as_u64()?).ok();
        Some(Pos { line: n("line")?, character: n("character")? })
    }

    /// The position, in UTF-16 units, of byte offset `index` of `text`.
    pub fn of(text: &str, index: usize) -> Pos {
        let before = &text[..floor_char(text, index)];
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        let n = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Pos { line: n(before.matches('\n').count()), character: n(utf16(&before[start..])) }
    }

    /// Its byte offset in `text`, its column in UTF-16 units: past the line's end, the line's end; past the last
    /// line, the text's end.
    pub fn index(self, text: &str) -> usize {
        let (start, line) = self.line_in(text);
        let mut at = 0;
        let reached = |(_, c): &(usize, char)| {
            let here = at;
            at += c.len_utf16();
            here >= self.character as usize
        };
        start + line.char_indices().find(reached).map_or(line.len(), |(i, _)| i)
    }

    /// [`Pos::index`] of a column a server that chose UTF-8 counts in bytes.
    pub fn index_utf8(self, text: &str) -> usize {
        let (start, line) = self.line_in(text);
        start + floor_char(line, self.character as usize)
    }

    /// Where its line starts in `text`, and the line without its end.
    fn line_in(self, text: &str) -> (usize, &str) {
        let start = text.split_inclusive('\n').take(self.line as usize).map(str::len).sum();
        (start, text[start..].split('\n').next().unwrap_or_default())
    }
}

/// How many UTF-16 code units `text` takes.
pub fn utf16(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

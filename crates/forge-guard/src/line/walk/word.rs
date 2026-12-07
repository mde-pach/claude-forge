//! A word's text without its quotes, and the command substitutions in it.

use tree_sitter::Node;

use super::{Scope, Walker, named, slice, text};
use crate::line::Word;

impl Walker<'_> {
    /// A word: its text without quotes; the substitutions in it are walked as commands.
    pub(super) fn word(&mut self, n: Node, src: &[u8]) -> Word {
        let mut w = Word::default();
        self.word_parts(n, src, &mut w);
        w
    }

    fn word_parts(&mut self, n: Node, src: &[u8], w: &mut Word) {
        let t = text(n, src);
        let (quoted, inner) = match n.kind() {
            "word" | "extglob_pattern" | "regex" | "variable_name" => (false, unescape_bare(t)),
            "raw_string" => (true, strip(t, 1, 1).to_owned()),
            "ansi_c_string" => (true, unescape_ansi(strip(t, 2, 1))),
            "string" => (true, unescape_dquoted(strip(t, 1, 1))),
            "translated_string" => (true, unescape_dquoted(strip(t, 2, 1))),
            "concatenation" => return self.concatenation(n, src, w),
            // an expansion, a substitution (`<(…)` has no `$`) or another node: its text as written
            kind => {
                w.text.push_str(t);
                w.dynamic |= kind.ends_with("substitution") || t.contains(['$', '`']);
                return self.substitution(n, src);
            }
        };
        w.text.push_str(&inner);
        w.quoted |= quoted;
        if quoted {
            // inside double quotes: the expansions and substitutions
            for k in named(n).into_iter().filter(|k| k.kind() != "string_content") {
                w.dynamic = true;
                self.substitution(k, src);
            }
        } else {
            w.dynamic |= t.contains(['$', '`']);
        }
    }

    /// The parts of a concatenation, the text between them read as bare.
    fn concatenation(&mut self, n: Node, src: &[u8], w: &mut Word) {
        let mut last = n.start_byte();
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            w.text.push_str(&unescape_bare(slice(src, last, k.start_byte())));
            if k.is_named() {
                self.word_parts(k, src, w);
            } else {
                w.text.push_str(&unescape_bare(text(k, src)));
            }
            last = k.end_byte();
        }
        w.text.push_str(&unescape_bare(slice(src, last, n.end_byte())));
    }

    /// Walks `n` when it is a command or process substitution, else the substitutions anywhere below it.
    fn substitution(&mut self, n: Node, src: &[u8]) {
        match n.kind() {
            "command_substitution" | "process_substitution" => self.nested(Scope::Own, |s| s.children(n, src)),
            _ => {
                for k in named(n) {
                    self.substitution(k, src);
                }
            }
        }
    }
}

fn strip(s: &str, front: usize, back: usize) -> &str {
    if s.len() >= front + back { s.get(front..s.len() - back).unwrap_or(s) } else { s }
}

/// An unquoted word: `\x` is `x`, a backslash-newline is nothing.
fn unescape_bare(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        if c == '\\' {
            match cs.next() {
                Some('\n') | None => {}
                Some(d) => out.push(d),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Inside double quotes, a backslash escapes only `$`, `` ` ``, `"`, `\` and newline.
fn unescape_dquoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.peek().copied() {
            Some(d @ ('$' | '`' | '"' | '\\')) => {
                cs.next();
                out.push(d);
            }
            Some('\n') => {
                cs.next();
            }
            _ => out.push('\\'),
        }
    }
    out
}

/// `$'…'`: the C escapes that matter here.
fn unescape_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('e' | 'E') => out.push('\u{1b}'),
            Some(d) => out.push(d),
            None => {}
        }
    }
    out
}

//! What a word holds once its quotes and backslashes are read, for the walk over the tree and the plain tokenizer.

/// An unquoted word: `\x` is `x`, a backslash-newline is nothing.
pub(super) fn unescape_bare(s: &str) -> String {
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
pub(super) fn unescape_dquoted(s: &str) -> String {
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
pub(super) fn unescape_ansi(s: &str) -> String {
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

//! Python's import statements, read as text.

/// The offset of the last quote of the string literal starting at `j` (its quote); of the end of its line when a
/// single-quoted one is not closed there.
fn skip_string(b: &[u8], mut j: usize) -> usize {
    let q = b[j];
    if b[j..].starts_with(&[q; 3]) {
        j += 3;
        while j < b.len() && !b[j..].starts_with(&[q; 3]) {
            j += if b[j] == b'\\' { 2 } else { 1 };
        }
        return j + 2;
    }
    j += 1;
    while j < b.len() && b[j] != q && b[j] != b'\n' {
        j += if b[j] == b'\\' { 2 } else { 1 };
    }
    j
}

/// The end of the logical line starting at `i`: its newline outside brackets (or `;` in an import), continuation
/// lines and comments included.
pub(super) fn line_end(b: &[u8], i: usize, is_import: bool) -> usize {
    let mut depth = 0i32;
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'#' => j += b[j..].iter().take_while(|&&c| c != b'\n').count() - 1,
            b'\\' if b.get(j + 1) == Some(&b'\n') => j += 1,
            b'\'' | b'"' => j = skip_string(b, j),
            b';' if depth <= 0 && is_import => break,
            b'\n' if depth <= 0 => break,
            _ => {}
        }
        j += 1;
    }
    j
}

/// The byte spans of the import statements of a Python source (`import …`, `from … import …`), continuation
/// lines included.
pub(super) fn import_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut line_start = 0;
    while line_start < b.len() {
        let i = line_start + b[line_start..].iter().take_while(|&&c| c == b' ' || c == b'\t').count();
        let rest = &text[i..];
        let is_import = ["import", "from"]
            .iter()
            .any(|k| rest.starts_with(k) && rest[k.len()..].starts_with([' ', '\t', '\\', '(']));
        let j = line_end(b, i, is_import);
        if is_import {
            out.push((i, j.min(b.len())));
        }
        line_start = j + 1;
    }
    out
}

/// The modules `text` imports (`from x import y`: `x` and `x.y`; relative ones keep their dots).
pub(super) fn imported(text: &str) -> Vec<String> {
    import_spans(text).into_iter().flat_map(|(a, b)| modules_of(&text[a..b])).collect()
}

/// The modules one import statement imports.
fn modules_of(statement: &str) -> Vec<String> {
    let statement = statement.replace(['(', ')', '\\', '\n'], " ");
    let words: Vec<&str> = statement.split('#').next().unwrap_or_default().split_whitespace().collect();
    // each without its `as <name>`
    let names = |listed: &[&str]| -> Vec<String> {
        listed.join(" ").split(',').filter_map(|p| p.split_whitespace().next()).map(str::to_owned).collect()
    };
    match words.as_slice() {
        ["import", modules @ ..] => names(modules),
        ["from", base, "import", listed @ ..] => {
            let sep = if base.ends_with('.') { "" } else { "." };
            let listed = names(listed).into_iter().filter(|name| name != "*");
            std::iter::once((*base).to_owned()).chain(listed.map(|name| format!("{base}{sep}{name}"))).collect()
        }
        _ => Vec::new(),
    }
}

//! Shell words: quoting words for a person to read or paste as a POSIX command line, the words braces stand for, and
//! the one launcher script.

/// Quotes `word` for a POSIX shell: unchanged when it holds only safe characters, else in single quotes.
pub fn quote(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "@%+=:,./_-".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// Joins words into one command line, each quoted as needed.
pub fn join<S: AsRef<str>>(words: &[S]) -> String {
    words.iter().map(|w| quote(w.as_ref())).collect::<Vec<_>>().join(" ")
}

/// The words `text` stands for once its braces are expanded (`a.{b,c}` is `a.b` and `a.c`), in order; past 64, `text`
/// alone. As in a shell, braces with no comma and those of `${NAME}` are text.
pub fn expand_braces(text: &str) -> Vec<String> {
    const MOST: usize = 64;
    let (mut done, mut left) = (Vec::new(), vec![text.to_owned()]);
    while let Some(next) = left.pop() {
        match first_braces(&next) {
            Some(each) => left.extend(each.into_iter().rev()),
            None => done.push(next),
        }
        if done.len() + left.len() > MOST {
            return vec![text.to_owned()];
        }
    }
    done
}

/// `text` with each part of its first braces holding a comma in their place; `None` without any.
fn first_braces(text: &str) -> Option<Vec<String>> {
    for (open, _) in text.match_indices('{').filter(|(i, _)| !text[..*i].ends_with('$')) {
        let (mut depth, mut from, mut parts) = (0, open + 1, Vec::new());
        for (i, c) in text[open..].char_indices().map(|(i, c)| (open + i, c)) {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 1 => {
                    parts.push(&text[from..i]);
                    from = i + 1;
                }
                _ => {}
            }
            if depth == 0 {
                if parts.is_empty() {
                    break;
                }
                parts.push(&text[from..i]);
                let (before, after) = (&text[..open], &text[i + 1..]);
                return Some(parts.iter().map(|part| format!("{before}{part}{after}")).collect());
            }
        }
    }
    None
}

/// Writes at `path` the one launcher script Forge writes: `#!/bin/sh` running `argv` (each word quoted as needed)
/// with the caller's arguments, `0700` (`Mode::PrivateExecutable`). Written whole, so a run reading it at once sees
/// the old one or the new one; left as it is when it already says the same.
pub fn write_launcher<S: AsRef<str>>(path: &std::path::Path, argv: &[S]) -> Result<(), crate::fs::WriteError> {
    let script = format!("#!/bin/sh\nexec {} \"$@\"\n", join(argv));
    if std::fs::read(path).is_ok_and(|now| now == script.as_bytes()) {
        return Ok(());
    }
    crate::fs::write_atomic(path, script.as_bytes(), crate::fs::Mode::PrivateExecutable)
}

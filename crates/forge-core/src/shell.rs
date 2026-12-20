//! Shell words: quoting words for a person to read or paste as a POSIX command line, and the one launcher script.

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

//! Shell words: splitting a command line written in pack data or configuration the way a POSIX shell splits words
//! (no expansion, no operators), and quoting words back for a person to read or paste.
//!
//! This is not the guard's command parser (that one understands pipelines, redirections and substitutions); it is
//! for plain argument lists.

/// A command line that does not split into words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ShellWordsError {
    /// A `'` or `"` is never closed.
    #[error("unterminated quote")]
    UnterminatedQuote,
    /// The line ends with a lone `\`.
    #[error("a trailing backslash escapes nothing")]
    TrailingBackslash,
}

/// Splits `line` into words: blanks separate words; `'…'` is literal; `"…"` is literal except `\` before `$`, `` ` ``,
/// `"`, `\` or a newline; `\` outside quotes takes the next character literally (a `\` newline is removed).
pub fn split(line: &str) -> Result<Vec<String>, ShellWordsError> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(x) => word.push(x),
                        None => return Err(ShellWordsError::UnterminatedQuote),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('\n') => {}
                            Some(x @ ('$' | '`' | '"' | '\\')) => word.push(x),
                            Some(x) => {
                                word.push('\\');
                                word.push(x);
                            }
                            None => return Err(ShellWordsError::UnterminatedQuote),
                        },
                        Some(x) => word.push(x),
                        None => return Err(ShellWordsError::UnterminatedQuote),
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(x) => {
                    in_word = true;
                    word.push(x);
                }
                None => return Err(ShellWordsError::TrailingBackslash),
            },
            other => {
                in_word = true;
                word.push(other);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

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

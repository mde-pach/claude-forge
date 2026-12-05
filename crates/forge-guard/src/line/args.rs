//! A command's arguments as options and positionals (spec 04.104).
//!
//! A word starting with `-` (not `-` alone) is an option, up to a `--`, after which all are positionals. `--x=v` is
//! `--x` with the value `v`. An option that takes a value takes the next word. A single-dash word of letters and
//! digits (`-rf`, `-uf`) is also a cluster of one-letter options.

use super::Word;

/// Options (each with its value) and positionals.
#[derive(Debug, Clone, Default)]
pub struct Args<'a> {
    /// Options as written, each with its value (attached with `=`, or the next word).
    pub options: Vec<(&'a str, Option<&'a str>)>,
    /// Positional words.
    pub positionals: Vec<&'a str>,
}

impl<'a> Args<'a> {
    /// `words` read as options and positionals; `takes_value`: whether an option takes the next word.
    pub fn read(words: &'a [Word], takes_value: impl Fn(&str) -> bool) -> Args<'a> {
        let mut a = Args::default();
        let mut i = 0;
        while i < words.len() {
            let w = words[i].text.as_str();
            if w == "--" {
                a.positionals
                    .extend(words[i + 1..].iter().map(|w| w.text.as_str()));
                break;
            }
            if w.starts_with('-') && w.len() > 1 {
                if let Some((n, v)) = w.split_once('=') {
                    a.options.push((n, Some(v)));
                } else if takes_value(w) {
                    a.options
                        .push((w, words.get(i + 1).map(|w| w.text.as_str())));
                    i += 1;
                } else {
                    a.options.push((w, None));
                }
            } else {
                a.positionals.push(w);
            }
            i += 1;
        }
        a
    }

    /// Whether option `flag` is given: `--force` (also `--force=x`, not `--force-with-lease`), `-f` (also inside a
    /// cluster `-uf`, or with a value attached by `.` or `=`: `-i.bak`); `--x=v` asks for that value.
    pub fn has(&self, flag: &str) -> bool {
        let (name, want) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (flag, None),
        };
        let short = name.len() == 2 && name.starts_with('-') && name != "--";
        self.options.iter().any(|&(o, v)| {
            if o == name {
                return want.is_none_or(|w| v == Some(w));
            }
            if !short || o.starts_with("--") || want.is_some() {
                return false;
            }
            let letter = name.as_bytes()[1];
            let body = &o.as_bytes()[1..];
            if body.iter().all(u8::is_ascii_alphanumeric) {
                return body.contains(&letter);
            }
            body.first() == Some(&letter) && matches!(body.get(1), Some(b'.' | b'='))
        })
    }
}

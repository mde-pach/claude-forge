//! A command's arguments read through its option vocabulary (spec 04.104): the one tokenizer every reading of
//! options uses (subcommands, matchers, wrappers, runners, scripts, stdin, launchers, installs, pathspecs).
//!
//! A word starting with `-` (or `+`, for a command one of whose options does) other than `-` alone is an option, up
//! to a `--`, after which every word is a positional. `--x=v` (or `-x=v`) is `--x` with the value `v`. An option of a class
//! that takes a word takes the next word. A single-dash word that is not listed is a two-letter option with its
//! value attached (`-Cdir`) when that option takes one; else, where options cluster, several one-letter options
//! (`-rf`), the first that takes a value taking the rest of the word, or the next word (`-lc 'cmd'`).

use super::Word;
use crate::model::{OptionClass, Options};

/// One option, as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Opt<'a> {
    /// Its index in the words.
    pub(crate) at: usize,
    /// The word as written.
    pub(crate) text: &'a str,
    /// Its name: the word without `=value` or an attached value (a cluster keeps the whole word).
    pub(crate) name: &'a str,
    /// Its value: attached, or the next word for an option that takes one.
    pub(crate) value: Option<&'a str>,
    /// The index of the word after it (and after its value).
    pub(crate) next: usize,
}

impl Opt<'_> {
    /// The one-letter options a single-sign word is written as: its first letter (`-C` of `-Cdir`), and with
    /// `clusters` every letter of a word of letters and digits (`-r`, `-f` of `-rf`).
    fn letters(&self, clusters: bool) -> Vec<String> {
        let t = self.text;
        let Some(sign) = t.chars().next().filter(|_| t.len() > 2 && !t.starts_with("--")) else {
            return Vec::new();
        };
        let body = &t[sign.len_utf8()..];
        let all = clusters && body.bytes().all(|b| b.is_ascii_alphanumeric());
        body.chars().take(if all { body.len() } else { 1 }).map(|c| format!("{sign}{c}")).collect()
    }
}

/// One word of the arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arg<'a> {
    /// An option.
    Opt(Opt<'a>),
    /// A positional word, by index.
    Positional(usize),
    /// `--`, by index: every word after it is a positional.
    End(usize),
}

/// What tells option words apart.
pub(crate) trait Vocabulary {
    /// Whether the option `name` takes a value.
    fn takes_value(&self, name: &str) -> bool;

    /// Whether options may start with `+`.
    fn plus(&self) -> bool;

    /// Whether several letters after one dash are several options.
    fn clusters(&self) -> bool;
}

impl Vocabulary for Options {
    fn takes_value(&self, name: &str) -> bool {
        Options::takes_value(self, name)
    }

    fn plus(&self) -> bool {
        Options::plus(self)
    }

    fn clusters(&self) -> bool {
        Options::clusters(self)
    }
}

/// The words from `from` on, read through `vocab`, in order.
pub(crate) fn tokens<'a, V: Vocabulary + ?Sized>(words: &'a [Word], from: usize, vocab: &V) -> Vec<Arg<'a>> {
    let mut out = Vec::new();
    let mut i = from;
    while let Some(word) = words.get(i) {
        let (at, text) = (i, word.text.as_str());
        i += 1;
        if text == "--" {
            out.push(Arg::End(at));
            out.extend((i..words.len()).map(Arg::Positional));
            break;
        }
        if text.len() < 2 || !(text.starts_with('-') || (text.starts_with('+') && vocab.plus())) {
            out.push(Arg::Positional(at));
            continue;
        }
        let next = words.get(i).map(|w| w.text.as_str());
        let short = text.len() > 2 && !text.starts_with("--") && text.is_char_boundary(2);
        let cluster = short && vocab.clusters() && text.bytes().skip(1).all(|b| b.is_ascii_alphanumeric());
        // the first letter of a cluster that takes a value
        let valued = (2..text.len())
            .filter(|_| cluster)
            .find(|&k| vocab.takes_value(&format!("{}{}", &text[..1], &text[k..=k])));
        let eq = text.split_once('=');
        let (name, value, takes_next) = match eq {
            Some((n, v)) if text.starts_with("--") => (n, Some(v), false),
            _ if vocab.takes_value(text) => (text, next, true),
            _ if short && vocab.takes_value(&text[..2]) => (&text[..2], Some(&text[2..]), false),
            Some((n, v)) => (n, Some(v), false),
            None => match valued {
                Some(k) if k + 1 < text.len() => (text, Some(&text[k + 1..]), false),
                Some(_) => (text, next, true),
                None => (text, None, false),
            },
        };
        i += usize::from(takes_next && next.is_some());
        out.push(Arg::Opt(Opt { at, text, name, value, next: i }));
    }
    out
}

/// Options (each with its value) and positionals.
#[derive(Debug, Clone, Default)]
pub(crate) struct Args<'a> {
    /// The options, in order.
    pub(crate) options: Vec<Opt<'a>>,
    /// Positional words.
    pub(crate) positionals: Vec<&'a str>,
}

impl<'a> Args<'a> {
    /// `words` read through `vocab`.
    pub(crate) fn read<V: Vocabulary + ?Sized>(words: &'a [Word], vocab: &'a V) -> Args<'a> {
        let mut a = Args::default();
        for arg in tokens(words, 0, vocab) {
            match arg {
                Arg::Opt(o) => a.options.push(o),
                Arg::Positional(i) => a.positionals.push(&words[i].text),
                Arg::End(_) => {}
            }
        }
        a
    }

    /// Whether option `flag` is given: `--force` (also `--force=x`, not `--force-with-lease`), `-f` (also inside a
    /// cluster `-uf`, or with a value attached by `.` or `=`: `-i.bak`); `--x=v` asks for that value.
    pub(crate) fn has(&self, flag: &str) -> bool {
        let (name, want) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (flag, None),
        };
        let short = name.len() == 2 && name.starts_with('-') && name != "--";
        self.options.iter().any(|o| {
            if o.name == name {
                return want.is_none_or(|w| o.value == Some(w));
            }
            if !short || o.text.starts_with("--") || want.is_some() {
                return false;
            }
            let letter = name.as_bytes()[1];
            let body = &o.text.as_bytes()[1..];
            if body.iter().all(u8::is_ascii_alphanumeric) {
                return body.contains(&letter);
            }
            body.first() == Some(&letter) && matches!(body.get(1), Some(b'.' | b'='))
        })
    }
}

impl Opt<'_> {
    /// Whether it is an option of `class` in `options`: by its name, or by the one-letter options it is written as.
    pub(crate) fn is(&self, options: &Options, class: OptionClass) -> bool {
        let list = options.of(class);
        list.iter().any(|x| x == self.name) || self.letters(options.clusters()).iter().any(|l| list.contains(l))
    }
}

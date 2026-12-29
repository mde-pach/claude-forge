//! A command's arguments read through its option vocabulary (spec 04.104): the one tokenizer every reading of
//! options uses (subcommands, matchers, wrappers, runners, scripts, stdin, launchers, installs, pathspecs).
//!
//! A word starting with `-` (or `+`, for a command one of whose options does) other than `-` alone is an option, up
//! to a `--`, after which every word is a positional. `--x=v` (or `-x=v`) is `--x` with the value `v`. An option of a kind
//! that takes a word takes the next word. A single-dash word that is not listed is a two-letter option with its
//! value attached (`-Cdir`) when that option takes one; else, where options combine, several one-letter options
//! (`-rf`), the first that takes a value taking the rest of the word, or the next word (`-lc 'cmd'`); what follows them
//! and is no letter is the text of the last (`-pi.bak`).

use super::{Word, is_option};
use crate::model::{Command, OptionKind, Options};

/// How an option word is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// By its name alone (`--force`, `-f`, a listed `-target`).
    Named,
    /// One-letter options after one sign (`-rf`).
    Letters,
    /// A one-letter option, then its text: options do not combine there, or it is a word (`-auto-approve`).
    Letter,
}

/// One option, as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Opt<'a> {
    /// Its word, without `=value` or an attached value.
    pub(crate) name: &'a str,
    /// Its value: attached, or the next word for an option that takes one.
    pub(crate) value: Option<&'a str>,
    /// The index of the word after it (and after its value).
    pub(crate) next: usize,
    written: Written,
}

impl Opt<'_> {
    /// Whether it gives the option `flag`: by its name, or as one of the one-letter options it is written as. Of
    /// those, only the last has its value.
    pub(crate) fn gives(&self, flag: &str) -> bool {
        self.name == flag
            || flag.len() == 2
                && match self.written {
                    Written::Named => false,
                    // text no letter reads belongs to the last (`-pi.bak`)
                    Written::Letters => {
                        let mut letters = self.name[1..].chars().take_while(char::is_ascii_alphanumeric);
                        flag.starts_with(&self.name[..1]) && letters.any(|c| flag.ends_with(c))
                    }
                    Written::Letter => self.name.starts_with(flag),
                }
    }

    /// Whether it is an option of `kind` in `options`.
    pub(crate) fn is(&self, options: &Options, kind: OptionKind) -> bool {
        options.of(kind).iter().any(|x| self.gives(x))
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

impl<'a> Arg<'a> {
    /// The option, if it is one.
    pub(crate) fn option(&self) -> Option<&Opt<'a>> {
        if let Arg::Opt(o) = self { Some(o) } else { None }
    }

    /// The index of the positional word, if it is one.
    pub(crate) fn positional(&self) -> Option<usize> {
        if let Arg::Positional(i) = self { Some(*i) } else { None }
    }
}

/// What tells option words apart.
pub(crate) trait Vocabulary {
    /// Whether the option `name` is listed.
    fn lists(&self, name: &str) -> bool;

    /// Whether the option `name` takes a value.
    fn takes_value(&self, name: &str) -> bool;

    /// Whether options may start with `+`.
    fn plus(&self) -> bool;

    /// Whether several letters after one dash are several options.
    fn clusters(&self) -> bool;
}

/// A subcommand's options.
impl Vocabulary for Options {
    fn lists(&self, name: &str) -> bool {
        Options::lists(self, name)
    }

    fn takes_value(&self, name: &str) -> bool {
        Options::takes_value(self, name)
    }

    fn plus(&self) -> bool {
        Options::plus(self)
    }

    fn clusters(&self) -> bool {
        true
    }
}

/// A command's own options.
impl Vocabulary for Command {
    fn lists(&self, name: &str) -> bool {
        self.options.lists(name)
    }

    fn takes_value(&self, name: &str) -> bool {
        self.options.takes_value(name)
    }

    fn plus(&self) -> bool {
        self.options.plus()
    }

    fn clusters(&self) -> bool {
        self.options_combine
    }
}

/// The option word `text`, `next` being the word after it: its name, its value, whether that value is `next`, and how it
/// is written.
fn option<'a, V: Vocabulary + ?Sized>(
    text: &'a str,
    next: Option<&'a str>,
    vocab: &V,
) -> (&'a str, Option<&'a str>, bool, Written) {
    let long = text.starts_with("--");
    if let Some((name, value)) = text.split_once('=')
        && (long || vocab.lists(name))
    {
        return (name, Some(value), false, Written::Named);
    }
    if vocab.takes_value(text) {
        return (text, next, true, Written::Named);
    }
    if long || text.len() == 2 || vocab.lists(text) || !text.is_char_boundary(2) {
        return (text, None, false, Written::Named);
    }
    unlisted(text, next, vocab)
}

/// The same of a single-dash word that is not listed: a two-letter option with its value attached (`-Cdir`), one with
/// `=value`, or one-letter options.
fn unlisted<'a, V: Vocabulary + ?Sized>(
    text: &'a str,
    next: Option<&'a str>,
    vocab: &V,
) -> (&'a str, Option<&'a str>, bool, Written) {
    if vocab.takes_value(&text[..2]) {
        return (&text[..2], Some(&text[2..]), false, Written::Named);
    }
    if let Some((name, value)) = text.split_once('=') {
        return (name, Some(value), false, Written::Named);
    }
    let letters = 1 + text.bytes().skip(1).take_while(u8::is_ascii_alphanumeric).count();
    if !vocab.clusters() || letters == 1 || text[letters..].starts_with('-') {
        return (text, None, false, Written::Letter);
    }
    // the first letter that takes a value takes the rest of the word, or the next word
    match (2..letters).find(|&k| vocab.takes_value(&format!("{}{}", &text[..1], &text[k..=k]))) {
        Some(k) if k + 1 < text.len() => (&text[..=k], Some(&text[k + 1..]), false, Written::Letters),
        Some(_) => (text, next, true, Written::Letters),
        None => (text, None, false, Written::Letters),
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
        if !(is_option(text) || (text.len() > 1 && text.starts_with('+') && vocab.plus())) {
            out.push(Arg::Positional(at));
            continue;
        }
        let next = words.get(i).map(|w| w.text.as_str());
        let (name, value, takes_next, written) = option(text, next, vocab);
        i += usize::from(takes_next && next.is_some());
        out.push(Arg::Opt(Opt { name, value, next: i, written }));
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
}

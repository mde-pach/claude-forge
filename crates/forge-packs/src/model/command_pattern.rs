//! A command as a policy writes it (spec 04 Formats, "Commands"): typed as in a shell (`git push {-f,--force}`), read
//! once into what must hold of a simple command. How it holds on a parsed line is the guard's (forge-guard reads lines).

use forge_core::shell::expand_braces;
use schemars::JsonSchema;
use serde::Deserialize;

use super::guard::Wild;
use super::guard::written::{Named, placed};
use super::values::Pattern;
use crate::fields::{OneOrMany, refused_at};

/// A word: one of several, `*` standing for any text, or a regular expression.
#[derive(Debug, Clone)]
pub enum WordPattern {
    /// Any of these.
    Any(Vec<Wild>),
    /// A regular expression.
    Regex(Pattern),
}

impl WordPattern {
    /// Whether the word `text` matches.
    pub fn matches(&self, text: &str) -> bool {
        match self {
            WordPattern::Any(words) => words.iter().any(|w| w.matches(text)),
            WordPattern::Regex(re) => re.is_match(text),
        }
    }
}

/// An option (`--force`), or an option with a value (`--replicas=0`).
#[derive(Debug, Clone)]
pub struct OptionPattern {
    /// Its name, dashes included.
    pub name: String,
    /// Its value; `None`: with or without one.
    pub value: Option<WordPattern>,
}

impl OptionPattern {
    /// Whether the pattern says that the option takes a value, which may then be the next word. A long option after
    /// one dash (`-lock=false`) has its value only after `=`.
    pub fn takes_value(&self) -> bool {
        self.value.is_some() && (self.name.starts_with("--") || self.name.len() == 2)
    }
}

/// What a command pipes into.
#[derive(Debug, Clone)]
pub enum PipesTo {
    /// Any command (`| *`).
    Anything,
    /// One of these commands, when it runs what it reads (`| {sh,bash}`).
    Runner(WordPattern),
}

/// A simple command (spec 04.110): everything given must hold at one command position.
#[derive(Debug, Clone, Default)]
pub struct CommandMatcher {
    /// One of these variables is set to a matching value (`HUSKY=*`); empty: whatever is set.
    pub sets: Vec<(String, Wild)>,
    /// The command's name; `None`: whatever command.
    pub name: Option<WordPattern>,
    /// Its first words that are no options, in order.
    pub words: Vec<WordPattern>,
    /// A word somewhere after them (`** down`).
    pub later: Option<WordPattern>,
    /// The options given: one of each group.
    pub options: Vec<Vec<OptionPattern>>,
    /// What it pipes into.
    pub pipes_to: Option<PipesTo>,
    /// A file it is redirected into.
    pub writes: Option<WordPattern>,
    /// The options not given (`without`).
    pub without: Vec<OptionPattern>,
    /// Any other of its words, options and their values included (`word`).
    pub word: Option<Pattern>,
    /// The same, or what the command reads on its input (`word_or_stdin`).
    pub word_or_stdin: Option<Pattern>,
}

impl CommandMatcher {
    /// The command typed as `text`, written at the pointer `at`.
    pub(crate) fn typed(text: &str, at: &str, named: &Named) -> Result<CommandMatcher, String> {
        pattern(&named.put(text)).map_err(|why| refused_at(at, why))
    }
}

/// The keys that tell a command: the command as it is typed, and what a shell has no notation for.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandFields {
    /// A command as it is typed: `git push {-f,--force}`; a list, any of them.
    command: Option<OneOrMany<String>>,
    /// A regular expression one of the words after those `command` names matches, options and their values included.
    word: Option<String>,
    /// The same, or what the command is given on its input matches (a heredoc, a here-string).
    word_or_stdin: Option<String>,
    /// The options that are not given: with one of them, the command is left alone.
    without: Option<OneOrMany<String>>,
}

impl CommandFields {
    /// The keys given besides `command`.
    fn besides(&self) -> impl Iterator<Item = &'static str> {
        let given = [
            ("word", self.word.is_some()),
            ("word_or_stdin", self.word_or_stdin.is_some()),
            ("without", self.without.is_some()),
        ];
        given.into_iter().filter_map(|(key, given)| given.then_some(key))
    }

    /// The commands told at the pointer `at`, any of them; none when no command is.
    pub(crate) fn read(&self, at: &str, named: &Named) -> Result<Vec<CommandMatcher>, String> {
        let Some(commands) = &self.command else {
            return match self.besides().next() {
                Some(key) => Err(refused_at(&format!("{at}/{key}"), format!("{key} says more of a `command`"))),
                None => Ok(Vec::new()),
            };
        };
        let regex = |key: &str, text: &Option<String>| {
            let text = text.as_ref().map(|t| compiled(&named.put(t))).transpose();
            text.map_err(|why| refused_at(&format!("{at}/{key}"), why))
        };
        let (word, word_or_stdin) = (regex("word", &self.word)?, regex("word_or_stdin", &self.word_or_stdin)?);
        let mut without = Vec::new();
        for option in self.without.iter().flat_map(OneOrMany::as_slice) {
            let token = Token::read(option).map_err(|why| refused_at(&format!("{at}/without"), why))?;
            if !token.is_option() {
                let why = format!("{option}: `without` holds options, each starting with a dash");
                return Err(refused_at(&format!("{at}/without"), why));
            }
            without.extend(token.options());
        }
        let read = |(at, command): (String, &String)| {
            let (word, word_or_stdin, without) = (word.clone(), word_or_stdin.clone(), without.clone());
            Ok(CommandMatcher { word, word_or_stdin, without, ..CommandMatcher::typed(command, &at, named)? })
        };
        placed(commands, &format!("{at}/command"))?.into_iter().map(read).collect()
    }
}

/// A regular expression of a policy.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn compiled(text: &str) -> Result<Pattern, String> {
    Pattern::new(text).map_err(|e| e.to_string())
}

/// One word of a command as typed: the words its choices stand for, or what stands before a regular expression.
struct Token {
    words: Vec<String>,
    /// `re:…`, or the value of `--option=re:…`.
    regex: Option<Pattern>,
}

impl Token {
    fn read(text: &str) -> Result<Token, String> {
        let (before, regex) = match (text.strip_prefix("re:"), text.split_once("=re:")) {
            (Some(re), _) => (None, Some(re)),
            (None, Some((option, re))) => (Some(option), Some(re)),
            (None, None) => (Some(text), None),
        };
        let words = before.map(expand_braces).unwrap_or_default();
        let options = words.iter().filter(|w| is_option(w)).count();
        let open = |w: &String| w.match_indices('{').any(|(i, _)| !w[..i].ends_with('$'));
        // each of these would be read as something else than it says, and hold for nothing
        let why = if words.iter().any(|w| open(w) || w.starts_with("re:")) {
            "braces hold a choice of words, {a,b}, or a name of `let`; a regular expression stands outside of them"
        } else if words.iter().any(|w| w.contains(['\'', '"'])) {
            "no quotes here; a word holding a space is written re:…, the space \\s"
        } else if words.iter().any(|w| w == "--") {
            "options end at `--`; a command given one is `word: ^--$`"
        } else if options > 0 && options < words.len() {
            "a choice holds options or other words, not both"
        } else if regex.is_some() && !words.is_empty() && options == 0 {
            "only an option has a value here; a word is re:…"
        } else {
            return Ok(Token { words, regex: regex.map(compiled).transpose()? });
        };
        Err(format!("{text}: {why}"))
    }

    fn is_option(&self) -> bool {
        self.words.iter().any(|w| is_option(w))
    }

    /// The options it stands for.
    fn options(self) -> Vec<OptionPattern> {
        let Token { words, regex } = self;
        let option = |word: String| match (&regex, word.split_once('=')) {
            (Some(re), _) => OptionPattern { name: word, value: Some(WordPattern::Regex(re.clone())) },
            (None, Some((name, value))) => {
                OptionPattern { name: name.to_owned(), value: Some(WordPattern::Any(vec![Wild::new(value)])) }
            }
            (None, None) => OptionPattern { name: word, value: None },
        };
        words.into_iter().map(option).collect()
    }

    /// The word it stands for.
    fn word(self) -> Result<WordPattern, String> {
        match self.regex {
            _ if self.is_option() => Err(format!("{}: a word stands here, not an option", self.words.join(", "))),
            Some(re) => Ok(WordPattern::Regex(re)),
            None => Ok(WordPattern::Any(self.words.iter().map(|w| Wild::new(w)).collect())),
        }
    }

    /// The variables it sets, when it stands before a command and does.
    fn sets(&self) -> Option<Vec<(String, Wild)>> {
        let set = |word: &String| {
            let (name, value) = word.split_once('=')?;
            let variable = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            variable.then(|| (name.to_owned(), Wild::new(value)))
        };
        if self.regex.is_some() { None } else { self.words.iter().map(set).collect() }
    }
}

fn is_option(word: &str) -> bool {
    word.starts_with('-') && word.len() > 1
}

/// What stands after the first `mark` of `words`, which keeps what stands before it.
fn cut<'a>(words: &mut Vec<&'a str>, mark: &str) -> Option<Vec<&'a str>> {
    let at = words.iter().position(|w| *w == mark)?;
    let after = words.split_off(at);
    Some(after[1..].to_vec())
}

/// The command `text` tells.
fn pattern(text: &str) -> Result<CommandMatcher, String> {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    // what it is piped into ends the command, then the file it is written to, then the word looked for anywhere
    let (into, file, later) = (cut(&mut words, "|"), cut(&mut words, ">"), cut(&mut words, "**"));
    let one = |mark: &str, after: Vec<&str>| match after[..] {
        [word] => Token::read(word)?.word(),
        _ => Err(format!("one word stands after {mark}, and ends the command")),
    };
    let mut read = CommandMatcher {
        writes: file.map(|after| one(">", after)).transpose()?,
        pipes_to: match into {
            Some(after) if after == ["*"] => Some(PipesTo::Anything),
            Some(after) => Some(PipesTo::Runner(one("|", after)?)),
            None => None,
        },
        ..CommandMatcher::default()
    };
    let mut words = words.into_iter().map(Token::read).collect::<Result<Vec<_>, _>>()?.into_iter().peekable();
    while let Some(sets) = words.peek().and_then(Token::sets) {
        read.sets.extend(sets);
        words.next();
    }
    match words.next() {
        Some(any) if any.words == ["*"] => {}
        Some(name) => read.name = Some(name.word()?),
        None if read.sets.is_empty() || later.is_some() || read.pipes_to.is_some() || read.writes.is_some() => {
            return Err("no command is given (* is any)".into());
        }
        None => {}
    }
    for word in words {
        if word.is_option() {
            read.options.push(word.options());
        } else {
            read.words.push(word.word()?);
        }
    }
    if let Some(after) = later {
        let [word, options @ ..] = &after[..] else { return Err("one word stands after **".into()) };
        read.later = Some(Token::read(word)?.word()?);
        for option in options {
            let token = Token::read(option)?;
            if !token.is_option() {
                return Err(format!("{option}: one word stands after **, then only options"));
            }
            read.options.push(token.options());
        }
    }
    Ok(read)
}

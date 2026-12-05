//! A command read with its grammar (§9.7, `forge_packs::cli`): its options before the
//! subcommand (some move the directory it runs in), the subcommand, and what that does.

use std::path::Path;
use std::sync::Arc;

use forge_packs::cli::{Cli, Commands, Does, Exec, Options, Sub};

use crate::parse::{Dir, Word, basename, chdir};

/// Whether `w` is written as an option (`-x`, `--x`; not `-` alone).
pub fn is_option(w: &str) -> bool {
    w.starts_with('-') && w.len() > 1
}

/// The command at a command position, read with its grammar.
#[derive(Debug, Clone)]
pub struct Call {
    pub cli: Arc<Cli>,
    /// Its name (the word's basename).
    pub name: String,
    /// Where it is in the words.
    pub p: usize,
    /// The subcommand, by index in the grammar's.
    pub sub: Option<usize>,
    /// The command and its subcommand as written (`npm ci`, `yarn`).
    pub typed: String,
    /// The first word after the subcommand; without one, after the command's own options (for a
    /// command without subcommands: right after its name).
    pub at: usize,
    /// The options before the subcommand.
    pub pre: Vec<usize>,
    /// Where it runs, its directory options followed.
    pub dir: Dir,
    /// Alone (no subcommand, only the options its `alone` allows).
    pub alone: bool,
}

impl Call {
    /// The command at `p` of `words`, run from `dir`, when its grammar is known.
    pub fn at(
        grammar: &Commands,
        words: &[Word],
        p: usize,
        dir: &Dir,
        home: Option<&Path>,
    ) -> Option<Call> {
        let name = basename(&words.get(p)?.text).to_string();
        let cli = grammar.get(&name)?;
        let t = |i: usize| words.get(i).map(|w| w.text.as_str());
        let mut call = Call {
            cli: cli.clone(),
            typed: name.clone(),
            name,
            p,
            sub: None,
            at: p + 1,
            pre: Vec::new(),
            dir: dir.clone(),
            alone: false,
        };
        if cli.subcommands.is_empty() && cli.alone.is_none() {
            return Some(call);
        }
        let mut j = p + 1;
        while let Some(o) = t(j) {
            if !is_option(o) {
                break;
            }
            call.pre.push(j);
            if cli.options.dir.iter().any(|d| d == o) {
                call.dir = match words.get(j + 1) {
                    Some(x) => chdir(&call.dir, x, home),
                    None => Dir::Unknown,
                };
            } else if let Some(v) = cli
                .options
                .dir
                .iter()
                .filter(|d| d.starts_with("--"))
                .find_map(|d| o.strip_prefix(d.as_str())?.strip_prefix('='))
            {
                call.dir = chdir(&call.dir, &Word::plain(v), home);
            }
            j += if cli.options.takes_value(o) { 2 } else { 1 };
        }
        call.at = j;
        let rest: Vec<&str> = words[j.min(words.len())..]
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        if let Some((sub, n)) = cli.sub(&rest) {
            let i = cli
                .subcommands
                .iter()
                .position(|s| std::ptr::eq(s, sub))
                .expect("a subcommand of the grammar");
            call.sub = Some(i);
            call.typed = format!("{} {}", call.typed, rest[..n].join(" "));
            call.at = j + n;
        } else if let Some(a) = &cli.alone {
            call.alone = rest.is_empty()
                && call
                    .pre
                    .iter()
                    .all(|&i| a.options.iter().any(|o| o == &words[i].text));
        }
        Some(call)
    }

    pub fn subcommand(&self) -> Option<&Sub> {
        self.sub.map(|i| &self.cli.subcommands[i])
    }

    /// What it does: its subcommand's, the command's own (one without subcommands), or what it
    /// does alone.
    pub fn does(&self) -> Option<Does> {
        match self.subcommand() {
            Some(s) => s.does,
            None if self.alone => self.cli.alone.as_ref().map(|a| a.does),
            None if self.cli.subcommands.is_empty() => self.cli.does,
            None => None,
        }
    }

    /// The options of what it does: its subcommand's, else the command's.
    pub fn options(&self) -> &Options {
        match self.subcommand() {
            Some(s) => &s.options,
            None => &self.cli.options,
        }
    }

    pub fn exec(&self) -> Option<&Exec> {
        match self.subcommand() {
            Some(s) => s.exec.as_ref(),
            None => self.cli.exec.as_ref(),
        }
    }

    /// The launcher as findings name it: the command and its subcommand's first name
    /// (`npm exec`, `uv tool run`, `npx`).
    pub fn launcher(&self) -> String {
        match self.subcommand() {
            Some(s) => format!("{} {}", self.name, s.sub[0]),
            None => self.name.clone(),
        }
    }

    /// Whether the word where its subcommand would be runs the project's binary of that name
    /// (`pnpm vitest`): none of its subcommands starts with it.
    pub fn runs_binary(&self, words: &[Word]) -> bool {
        self.cli.bins
            && self.sub.is_none()
            && words.get(self.at).is_some_and(|w| {
                !is_option(&w.text)
                    && !self
                        .cli
                        .subcommands
                        .iter()
                        .flat_map(|s| &s.sub)
                        .any(|n| n.split(' ').next() == Some(w.text.as_str()))
            })
    }
}

/// The first command after `j` that a runner runs: past its options (an option of `options`
/// that takes a value takes the next word), the next word; after `--`, the word after it; a
/// `module` option's value. None when the program is inline (a `program` option).
pub fn command_after(words: &[Word], mut j: usize, options: &Options) -> Option<usize> {
    while let Some(o) = words.get(j).map(|w| w.text.as_str()) {
        if o == "--" {
            return words.get(j + 1).map(|_| j + 1);
        }
        if options.program.iter().any(|p| {
            p == o
                || (p.len() == 2
                    && is_option(p)
                    && !p.starts_with("--")
                    && o.starts_with(p.as_str()))
        }) {
            return None;
        }
        if !is_option(o) {
            return Some(j);
        }
        if options.module.iter().any(|m| m == o) {
            return words.get(j + 1).map(|_| j + 1);
        }
        j += if options.takes_value(o) { 2 } else { 1 };
    }
    None
}

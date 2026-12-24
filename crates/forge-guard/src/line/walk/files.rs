//! The files a command names and what it does to each (spec 04.123, 09.42), from every directory it may run in.

use super::Walker;
use crate::line::args::{self, Arg};
use crate::line::{Dir, Dirs, Redirect, Word, basename, call, is_option};
use crate::model::{OptionClass, Options, Output};
use crate::touch::{File, Named, Touch, end_of};
use forge_core::relpath::{named, normalize_lexically, resolve};

impl Walker<'_> {
    /// The files the words of a command run in `dirs` name: what its last position runs says what it does to them.
    pub(super) fn touches(&mut self, words: &[Word], positions: &[usize], dirs: &Dirs) {
        let Some(&at) = positions.last() else { return };
        // what a wrapper or a runner is given
        for (i, w) in words[..at].iter().enumerate() {
            if !positions.contains(&i) && !is_option(&w.text) {
                self.word_names(w, &w.text, Touch::Unknown, dirs);
            }
        }
        let models = self.models;
        let Some(call) = call::Call::at(models, words, at) else {
            let unread = Options::default();
            return self.arguments(words, &args::tokens(words, at + 1, &unread), Touch::Unknown, dirs);
        };
        for (value, word) in call.pre.iter().filter_map(|o| Some((o.value?, words.get(o.next - 1)?))) {
            self.word_names(word, value, Touch::Unknown, dirs);
        }
        let home = self.start.home.as_deref();
        let dirs = dirs.map(|dir| call.runs_in(dir, home));
        let given = args::tokens(words, call.rest, call.options());
        let touch = call.touch(&given);
        let (output, given): (Vec<Arg<'_>>, Vec<Arg<'_>>) =
            given.into_iter().partition(|arg| matches!(arg, Arg::Opt(o) if o.is(call.options(), OptionClass::Output)));
        let last = given.iter().rev().find_map(|arg| if let Arg::Positional(i) = arg { Some(*i) } else { None });
        let mut written: Vec<(&Word, &str)> = output
            .iter()
            .filter_map(|arg| if let Arg::Opt(o) = arg { Some((words.get(o.next - 1)?, o.value?)) } else { None })
            .collect();
        let operands = given.iter().filter(|arg| matches!(arg, Arg::Positional(_))).count();
        let mut read = given;
        match &call.model.output {
            Some(Output::Last) if written.is_empty() && operands > 1 => {
                read.retain(|arg| !matches!((arg, last), (Arg::Positional(i), Some(last)) if *i == last));
                written.extend(last.map(|i| (&words[i], words[i].text.as_str())));
            }
            Some(Output::Prefix(prefix)) => {
                let after = |i: usize| Some((&words[i], words[i].text.strip_prefix(prefix.as_str())?));
                written
                    .extend(read.iter().filter_map(|arg| if let Arg::Positional(i) = arg { after(*i) } else { None }));
            }
            Some(Output::Last) | None => {}
        }
        for (word, path) in written {
            self.word_names(word, path, Touch::Changes, &dirs);
            // into a directory, each file takes its own name
            if matches!(call.model.output, Some(Output::Last)) {
                for arg in &read {
                    if let Arg::Positional(i) = arg {
                        let put = format!("{}/{}", path.trim_end_matches('/'), basename(&words[*i].text));
                        self.word_names(word, &put, Touch::Changes, &dirs);
                    }
                }
            }
        }
        self.arguments(words, &read, touch, &dirs);
    }

    /// The files `args` name: the positional words, and the options' values.
    fn arguments(&mut self, words: &[Word], args: &[Arg<'_>], touch: Touch, dirs: &Dirs) {
        for arg in args {
            match arg {
                Arg::Positional(i) => self.word_names(&words[*i], &words[*i].text, touch, dirs),
                Arg::Opt(o) => {
                    if let (Some(value), Some(word)) = (o.value, words.get(o.next - 1)) {
                        self.word_names(word, value, touch, dirs);
                    }
                }
                Arg::End(_) => {}
            }
        }
    }

    /// The files a statement is redirected from and to, opened where the shell is.
    pub(super) fn redirects(&mut self, redirects: &[Redirect]) {
        let dirs = self.dirs.clone();
        for r in redirects.iter().filter(|r| !r.target.text.starts_with("/dev/")) {
            let touch = match (r.writes_file(), r.reads_file()) {
                (true, _) if r.writes_whole() => Touch::Writes,
                (true, _) => Touch::Changes,
                (false, true) => Touch::Reads,
                (false, false) => continue,
            };
            self.names(&r.target.text, r.target.dynamic, (touch, Named::File), &dirs);
        }
    }

    /// The files the text `path` of the word `w` names, each alternative of its braces one.
    fn word_names(&mut self, w: &Word, path: &str, touch: Touch, dirs: &Dirs) {
        let mut each = vec![path.to_owned()];
        if !w.quoted {
            each = alternatives(path);
        }
        for path in each {
            self.names(&path, w.dynamic, (touch, Named::Word), dirs);
        }
    }

    /// Records the file `written` names from each of `dirs`; `dynamic`: it holds an expansion.
    fn names(&mut self, written: &str, dynamic: bool, (touch, how): (Touch, Named), dirs: &Dirs) {
        if written.is_empty() {
            return;
        }
        let (root, home) = (&self.start.root, self.start.home.as_deref());
        let (mut places, mut ends) = (Vec::new(), None);
        let mut add = |place| {
            if !places.contains(&place) {
                places.push(place);
            }
        };
        for dir in dirs.iter() {
            let path = if dynamic { self.value(written, dir) } else { written.to_owned() };
            let told = resolve(&path, dir.known(), home).filter(|_| !(dynamic && path.contains('`')));
            if let Some(place) = told {
                add(place);
            } else if let (Some(dir), false) = (dir.known(), dynamic) {
                // a `$` no shell reads
                add(named(&path, dir, home));
            } else {
                add(named(&path, dir.known().unwrap_or(&self.start.cwd), home));
                if let Some(end) = end_of(&path) {
                    add(normalize_lexically(&root.join(&end)));
                    ends = ends.or(Some(end));
                }
            }
        }
        let command = self.out.commands.len();
        self.out.files.push(File { written: written.to_owned(), touch, named: how, places, ends, command });
    }

    /// The text of `w` read in `dir`, the variables known replaced.
    pub(super) fn expanded(&self, w: &Word, dir: &Dir) -> String {
        if w.dynamic { self.value(&w.text, dir) } else { w.text.clone() }
    }

    /// `text` with the variables whose value is known: those the line set, `PWD`, and those of the line's start.
    fn value(&self, text: &str, dir: &Dir) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let braced = rest.strip_prefix("${").and_then(|r| r.split_once('}'));
            let (name, after) = braced.unwrap_or_else(|| {
                let bare = &rest[1..];
                bare.split_at(bare.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(bare.len()))
            });
            if let Some(value) = self.variable(name, dir) {
                out.push_str(&value);
                rest = after;
            } else {
                out.push('$');
                rest = &rest[1..];
            }
        }
        out + rest
    }

    fn variable(&self, name: &str, dir: &Dir) -> Option<String> {
        let start = &self.start.variables;
        let of_start = || start.iter().find(|(n, _)| n == name).map(|(_, value)| value.clone());
        match self.out.variable(name) {
            Some(value) => Some(value.to_owned()),
            None if name == "PWD" => dir.known().map(|d| d.display().to_string()),
            None => of_start(),
        }
    }
}

/// The words `text` stands for once its braces are expanded (`a.{b,c}` is `a.b` and `a.c`); past 64, `text` alone.
fn alternatives(text: &str) -> Vec<String> {
    const MOST: usize = 64;
    let (mut done, mut left) = (Vec::new(), vec![text.to_owned()]);
    while let Some(next) = left.pop() {
        match braces(&next) {
            Some(each) => left.extend(each),
            None => done.push(next),
        }
        if done.len() + left.len() > MOST {
            return vec![text.to_owned()];
        }
    }
    done
}

/// `text` with each part of its first braces holding a comma in their place; `None` without any.
fn braces(text: &str) -> Option<Vec<String>> {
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

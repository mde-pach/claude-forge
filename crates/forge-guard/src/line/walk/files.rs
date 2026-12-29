//! The files a command names and what it does to each (spec 04.123, 09.42), from every directory it may run in.

use super::Walker;
use crate::line::args::{self, Arg};
use crate::line::{Dirs, Redirect, Word, call, is_option};
use crate::model::{OptionKind, Options};
use crate::touch::{File, Named, Touch, end_of};
use forge_core::relpath::{name_of, named, normalize_lexically, resolve};
use forge_core::shell::expand_braces;

/// The operands that name files, by index: those after the words that say nothing more and the program, whichever an
/// option takes the place of (`sed -e x file`, `perl -e x file`).
fn operand_files(call: &call::Call<'_>, words: &[Word], given: &[Arg<'_>]) -> Vec<usize> {
    let count = |kind| given.iter().filter(|arg| matches!(arg, Arg::Opt(o) if o.is(call.options(), kind))).count();
    let first = usize::from(count(OptionKind::FirstOperand) > 0);
    let program = if call.operands().program() { count(OptionKind::InlineProgram).max(1) } else { 0 };
    let operands = given.iter().filter_map(Arg::positional);
    let before = (call.operands().values() + program).saturating_sub(first);
    operands.filter(|&i| !words[i].text.is_empty()).skip(before).collect()
}

/// Of the operands `files`, those the command writes: every one it edits in place, or its output, the last of several
/// where it reads the others, unless an option names it (`told`).
fn written_operands<'f>(call: &call::Call<'_>, files: &'f [usize], given: &[Arg<'_>], told: bool) -> &'f [usize] {
    let paths = call.operands().paths();
    let edits = || given.iter().filter_map(Arg::option).any(|o| o.is(call.options(), OptionKind::Writes));
    match call.operands().output() {
        None if paths && edits() => files,
        Some("") if !paths => files,
        Some("") if !told && files.len() > 1 => &files[files.len() - 1..],
        _ => &[],
    }
}

impl Walker<'_> {
    /// The files the words of a command run in `dirs` name: what its last position runs says what it does to them.
    pub(super) fn touches(&mut self, words: &[Word], positions: &[usize], dirs: &Dirs) {
        let Some(&at) = positions.last() else { return };
        // what a wrapper or a runner is given
        for (i, w) in words[..at].iter().enumerate() {
            if !positions.contains(&i) && !is_option(&w.text) {
                self.word_names(w, &w.text, (Touch::Unknown, Named::Word), dirs);
            }
        }
        let models = self.models;
        let Some(call) = call::Call::at(models, words, at) else {
            let unread = Options::default();
            return self.arguments(words, &args::tokens(words, at + 1, &unread), Touch::Unknown, dirs);
        };
        for (value, word) in call.pre.iter().filter_map(|o| Some((o.value?, words.get(o.next - 1)?))) {
            self.word_names(word, value, (Touch::Unknown, Named::Word), dirs);
        }
        let home = self.start.home.as_deref();
        let dirs = dirs.map(|dir| call.runs_in(words, dir, home));
        let given = args::tokens(words, call.rest, call.vocabulary());
        let touch = call.touch(&given);
        let (output, given): (Vec<Arg<'_>>, Vec<Arg<'_>>) =
            given.into_iter().partition(|arg| matches!(arg, Arg::Opt(o) if o.is(call.options(), OptionKind::Output)));
        let mut written: Vec<(&Word, &str)> =
            output.iter().filter_map(Arg::option).filter_map(|o| Some((words.get(o.next - 1)?, o.value?))).collect();
        let files = operand_files(&call, words, &given);
        let whole = written_operands(&call, &files, &given, !written.is_empty());
        written.extend(whole.iter().map(|&i| (&words[i], words[i].text.as_str())));
        let output = call.operands().output();
        if let Some(before) = output.filter(|before| !before.is_empty()) {
            written.extend(files.iter().filter_map(|&i| Some((&words[i], words[i].text.strip_prefix(before)?))));
        }
        let mut read = given;
        read.retain(|arg| arg.positional().is_none_or(|i| !whole.contains(&i)));
        // into a directory, each file takes its own name
        let copied = read.iter().filter(|_| call.operands().paths() && output == Some("")).filter_map(Arg::positional);
        let copied: Vec<&str> = copied.map(|i| name_of(&words[i].text)).collect();
        for (word, path) in written {
            self.word_names(word, path, (Touch::Changes, Named::File), &dirs);
            for name in &copied {
                let put = format!("{}/{name}", path.trim_end_matches('/'));
                self.word_names(word, &put, (Touch::Changes, Named::Word), &dirs);
            }
        }
        self.arguments(words, &read, touch, &dirs);
    }

    /// The files `args` name: the positional words, and the options' values.
    fn arguments(&mut self, words: &[Word], args: &[Arg<'_>], touch: Touch, dirs: &Dirs) {
        let named = (touch, Named::Word);
        for arg in args {
            match arg {
                Arg::Positional(i) => self.word_names(&words[*i], &words[*i].text, named, dirs),
                Arg::Opt(o) => {
                    if let (Some(value), Some(word)) = (o.value, words.get(o.next - 1)) {
                        self.word_names(word, value, named, dirs);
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
    fn word_names(&mut self, w: &Word, path: &str, named: (Touch, Named), dirs: &Dirs) {
        let mut each = vec![path.to_owned()];
        if !w.quoted {
            each = expand_braces(path);
        }
        for path in each {
            self.names(&path, w.dynamic, named, dirs);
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
}

//! The files a command names and what it does to each (spec 04.123, 09.42), from every directory it may run in.

use super::Walker;
use crate::line::args::{self, Arg};
use crate::line::{Dir, Dirs, Redirect, Word, call, is_option};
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
    let operands = given.iter().filter_map(|arg| if let Arg::Positional(i) = arg { Some(*i) } else { None });
    let before = (call.operands().values() + program).saturating_sub(first);
    operands.filter(|&i| !words[i].text.is_empty()).skip(before).collect()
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
        let mut written: Vec<(&Word, &str)> = output
            .iter()
            .filter_map(|arg| if let Arg::Opt(o) = arg { Some((words.get(o.next - 1)?, o.value?)) } else { None })
            .collect();
        let files = operand_files(&call, words, &given);
        let changes = given.iter().any(|arg| matches!(arg, Arg::Opt(o) if o.is(call.options(), OptionKind::Writes)));
        let (paths, output) = (call.operands().paths(), call.operands().output());
        let whole: &[usize] = match output {
            None if paths && changes => &files,
            Some("") if !paths => &files,
            // the last of several
            Some("") if written.is_empty() && files.len() > 1 => &files[files.len() - 1..],
            _ => &[],
        };
        written.extend(whole.iter().map(|&i| (&words[i], words[i].text.as_str())));
        if let Some(before) = output.filter(|before| !before.is_empty()) {
            written.extend(files.iter().filter_map(|&i| Some((&words[i], words[i].text.strip_prefix(before)?))));
        }
        let mut read = given;
        read.retain(|arg| !matches!(arg, Arg::Positional(i) if whole.contains(i)));
        for (word, path) in written {
            self.word_names(word, path, (Touch::Changes, Named::File), &dirs);
            // into a directory, each file takes its own name
            if paths && output == Some("") {
                for arg in &read {
                    if let Arg::Positional(i) = arg {
                        let put = format!("{}/{}", path.trim_end_matches('/'), name_of(&words[*i].text));
                        self.word_names(word, &put, (Touch::Changes, Named::Word), &dirs);
                    }
                }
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

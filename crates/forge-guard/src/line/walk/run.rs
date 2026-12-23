//! Reading a command: its wrappers and runners, the directory it moves to, and the command lines it runs.

use super::{Raw, Scope, Walker};
use crate::line::args::{self, Arg};
use crate::line::{
    Dir, Redirect, SimpleCommand, Stage, Word, basename, builtins, call, chdir, is_assignment, is_option,
};
use crate::model::{OptionClass, Options, Runs};
use crate::touch::{Touch, Touched};

impl Walker<'_> {
    /// Reads a command's wrappers and runners, records it, and walks the command lines it runs.
    pub(super) fn emit(&mut self, raw: Raw) {
        let Raw { mut assigns, mut words, redirects, input, stage } = raw;
        let n = words.len();
        let mut dir = self.dir.clone();
        let mut positions = Vec::new();
        // the tokenizer leaves assignments among the words
        let mut k = assignments(&words, 0, false, &mut assigns);
        // wrappers: a command that runs the one after its options
        while k < n {
            positions.push(k);
            let Some((next, operand)) = self.wrapped(&words, k, &mut dir) else { break };
            // env NAME=value cmd
            k = assignments(&words, next, true, &mut assigns);
            k += usize::from(operand && k < n);
        }
        let effective = positions.last().copied();
        // runners: npx X, uv run X, python -m X …
        while let Some(runs) = positions.last().and_then(|&e| call::runs_at(self.models, &words, e)) {
            let i = match runs {
                call::Runs::Word(i) => i,
                call::Runs::Attached(at, len) => detach(&mut words, at, len),
            };
            if i >= words.len() || positions.contains(&i) {
                break;
            }
            positions.push(i);
        }
        let cd_to = effective.and_then(|e| self.moves_to(&words, e, &dir));
        let runs = match effective {
            Some(e) if cd_to.is_none() => self.runs(&words, e, input.as_deref(), stage),
            _ => Vec::new(),
        };
        let files = self.files(&words, &positions, &redirects, &dir);
        self.out.commands.push(SimpleCommand {
            assigns,
            words,
            redirects,
            input,
            dir: dir.clone(),
            positions,
            stage,
            files,
            depth: self.depth,
            effective,
        });
        for (nested, scope) in runs {
            let saved = std::mem::replace(&mut self.dir, dir.clone());
            self.nested(scope, |w| match nested {
                Nested::Text(text) => w.script(&text),
                Nested::Words(words) => w.emit(Raw::words(words)),
            });
            if scope == Scope::Own {
                self.dir = saved;
            }
        }
        if let Some(d) = cd_to {
            self.dir = d;
        }
    }

    /// The files a command names ([`SimpleCommand::files`]): what its last position runs says what it does to its words.
    fn files(&self, words: &[Word], positions: &[usize], redirects: &[Redirect], dir: &Dir) -> Vec<Touched<'static>> {
        let home = self.home.as_deref();
        let call = positions.last().and_then(|&at| call::Call::at(self.models, words, at, dir, home));
        let touch = if call.as_ref().is_some_and(|c| c.only_reads(words)) { Touch::Reads } else { Touch::Unknown };
        let runs_in = call.as_ref().map_or(dir, |c| &c.dir);
        let argued = words.iter().enumerate().filter(|(i, _)| !positions.contains(i));
        let argued = argued.map(|(_, w)| (self.placed(&w.text, runs_in), touch));
        let redirected = redirects.iter().filter_map(|r| {
            let touch = match (r.writes_file(), r.reads_file()) {
                (true, _) => Touch::Changes,
                (false, true) => Touch::Reads,
                (false, false) => return None,
            };
            Some((self.placed(&r.target.text, dir), touch))
        });
        let named = argued.chain(redirected).filter(|(path, _)| !path.is_empty());
        named.map(|(path, touch)| Touched { path: path.into(), touch }).collect()
    }

    /// `path` as a command run in `dir` names it: as written, but from `dir` when it is relative and `dir` is not where
    /// the line starts.
    fn placed(&self, path: &str, dir: &Dir) -> String {
        match dir.known() {
            Some(dir) if dir != self.start && !path.is_empty() && !path.starts_with(['/', '~', '$']) => {
                dir.join(path).display().to_string()
            }
            _ => path.to_owned(),
        }
    }

    /// Where the command run by a wrapper at `k` starts, after the wrapper's options, and whether an operand comes
    /// first; `None` when the word is no wrapper or runs no command (`command -v x` only looks a name up;
    /// `env -S '…'` runs a command line, its `runs`). A `dir` option moves `dir`.
    fn wrapped(&self, words: &[Word], k: usize, dir: &mut Dir) -> Option<(usize, bool)> {
        let model = self.models.get(basename(&words[k].text))?;
        let (options, operand) = (&model.options, model.wrapper?.operand);
        let mut next = k + 1;
        for arg in args::tokens(words, k + 1, options) {
            match arg {
                Arg::Opt(o) if o.is(options, OptionClass::Lookup) || o.is(options, OptionClass::Split) => return None,
                Arg::Opt(o) => {
                    if o.is(options, OptionClass::Dir) {
                        *dir = o.value.map_or(Dir::Unknown, |v| chdir(dir, Some(v), self.home.as_deref()));
                    }
                    next = o.next;
                }
                Arg::End(i) => return Some((i + 1, operand)),
                Arg::Positional(i) => return Some((i, operand)),
            }
        }
        Some((next, operand))
    }

    /// Where the command at `e` moves the shell when it is `cd`, `pushd` or `popd`.
    fn moves_to(&self, words: &[Word], e: usize, dir: &Dir) -> Option<Dir> {
        let b = basename(&words[e].text);
        // `pushd` alone, or given a place in the stack, goes back to a directory it kept
        let from_stack = || words.get(e + 1).is_none_or(|w| w.text.starts_with(['+', '-']));
        match b {
            builtins::POPD => return Some(Dir::Unknown),
            builtins::PUSHD if from_stack() => return Some(Dir::Unknown),
            builtins::PUSHD | builtins::CHDIR => {}
            _ => return None,
        }
        let target = words[e + 1..].iter().find(|w| !is_option(&w.text));
        Some(chdir(dir, target.map(|w| w.text.as_str()), self.home.as_deref()))
    }

    /// The command lines the command at `e` runs besides its positions, as its model's `runs` say (04.99, 04.106).
    fn runs(&self, words: &[Word], e: usize, input: Option<&str>, stage: Option<Stage>) -> Vec<(Nested, Scope)> {
        let Some(model) = self.models.get(basename(&words[e].text)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut reads_input = true;
        for runs in &model.runs {
            match runs {
                Runs::Script { files, applets } => {
                    let from = match words.get(e + 1) {
                        _ if applets.is_empty() => e + 1,
                        Some(w) if applets.contains(&w.text) => e + 2,
                        _ => return Vec::new(),
                    };
                    match given(words, from, &model.options) {
                        Given::Text(text) => {
                            out.push((Nested::Text(text), Scope::Own));
                            reads_input = false;
                        }
                        Given::File => reads_input &= !*files,
                        Given::Nothing => {}
                    }
                }
                Runs::Input if reads_input => {
                    let text = input.map(str::to_owned).or_else(|| self.piped_into(stage?));
                    out.extend(text.map(|t| (Nested::Text(t), Scope::Own)));
                }
                Runs::Input => {}
                Runs::Arguments => out.push((Nested::Text(join_texts(&words[e + 1..])), Scope::Same)),
                Runs::Between { after, until } => out
                    .extend(between(&words[e + 1..], after, until).map(|ws| (Nested::Words(ws.to_vec()), Scope::Own))),
            }
        }
        out
    }

    /// The text the stage before `stage` pipes in, when the line holds it.
    fn piped_into(&self, stage: Stage) -> Option<String> {
        let index = stage.index.checked_sub(1)?;
        let prev = self.out.commands.iter().rev().find(|c| c.stage == Some(Stage { index, ..stage }))?;
        piped_text(prev)
    }
}

/// A command line a command runs.
enum Nested {
    /// Text, parsed as a script.
    Text(String),
    /// Words, read as one simple command.
    Words(Vec<Word>),
}

/// What a command that runs scripts is given: a script option's command line, a script file, or neither.
enum Given {
    Text(String),
    File,
    Nothing,
}

/// What the words from `from` give a command: the value of its first `script` option (a `split` option's with the
/// words after it), or a positional word (a script file).
fn given(words: &[Word], from: usize, options: &Options) -> Given {
    for arg in args::tokens(words, from, options) {
        match arg {
            Arg::Opt(o) if o.is(options, OptionClass::Split) => {
                let mut text = o.value.unwrap_or_default().to_owned();
                for w in &words[o.next.min(words.len())..] {
                    text.push(' ');
                    text.push_str(&w.text);
                }
                return Given::Text(text);
            }
            Arg::Opt(o) if o.is(options, OptionClass::Script) => {
                return o.value.map_or(Given::Nothing, |v| Given::Text(v.to_owned()));
            }
            Arg::Opt(_) | Arg::End(_) => {}
            Arg::Positional(_) => return Given::File,
        }
    }
    Given::Nothing
}

/// The text a pipeline stage writes, when the line holds it: a command fed a heredoc or here-string and given no
/// argument passes it on (`cat <<EOF | sh`); `echo` prints its arguments.
fn piped_text(prev: &SimpleCommand) -> Option<String> {
    let pe = prev.effective()?;
    if prev.name_at(pe) == builtins::ECHO {
        let args: Vec<&str> =
            prev.words[pe + 1..].iter().map(|w| w.text.as_str()).skip_while(|w| is_option(w)).collect();
        return Some(args.join(" "));
    }
    if prev.words.len() == pe + 1 {
        return prev.input.clone();
    }
    None
}

/// Makes the value attached to the option word at `at`, its last `len` bytes, a word of its own (`-mpip` is `-m pip`);
/// returns where it is.
fn detach(words: &mut Vec<Word>, at: usize, len: usize) -> usize {
    let mut value = words[at].clone();
    let option = &mut words[at].text;
    value.text = option.split_off(option.len() - len);
    option.truncate(option.trim_end_matches('=').len());
    words.insert(at + 1, value);
    at + 1
}

/// Moves the assignment words from `from` (`NAME=value`; quoted ones too when `quoted`) to `assigns`; returns where
/// they end.
fn assignments(words: &[Word], from: usize, quoted: bool, assigns: &mut Vec<(String, String)>) -> usize {
    let found = words.get(from..).unwrap_or(&[]).iter().take_while(|w| is_assignment(&w.text) && (quoted || !w.quoted));
    let before = assigns.len();
    assigns.extend(found.map(|w| {
        let (a, v) = w.text.split_once('=').unwrap_or_default();
        (a.to_owned(), v.to_owned())
    }));
    from + assigns.len() - before
}

/// The words between one of `after` and the next of `until` (`find . -exec rm {} ;`), the empty runs left out.
fn between<'a>(words: &'a [Word], after: &'a [String], until: &'a [String]) -> impl Iterator<Item = &'a [Word]> {
    let mut rest = words;
    std::iter::from_fn(move || {
        let start = rest.iter().position(|w| after.contains(&w.text))? + 1;
        let end = start + rest[start..].iter().position(|w| until.contains(&w.text))?;
        let found = &rest[start..end];
        rest = &rest[end + 1..];
        Some(found)
    })
    .filter(|ws| !ws.is_empty())
}

fn join_texts(ws: &[Word]) -> String {
    ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

//! Reading a command: its wrappers and runners, the directory it moves to, and the command lines it runs.

use super::flow::After;
use super::{Raw, Scope, Walker};
use crate::line::args::{self, Arg};
use crate::line::call::Given;
use crate::line::{Call, Dir, Dirs, SimpleCommand, Stage, Word, builtins, call, chdir, is_assignment, is_option};
use crate::model::{OptionKind, Options, Stdin};
use forge_core::relpath::name_of;

impl Walker<'_> {
    /// Reads a command's wrappers and runners, records it and the files it names, and walks the command lines it runs:
    /// where what follows it runs.
    pub(super) fn emit(&mut self, raw: Raw) -> After {
        let Raw { mut assigns, mut words, redirects, input, stage } = raw;
        let mut dirs = self.dirs.clone();
        let mut positions = Vec::new();
        let mut effective = None;
        // the tokenizer leaves assignments among the words
        let mut k = assignments(&words, 0, false, &mut assigns);
        while k < words.len() && !positions.contains(&k) {
            positions.push(k);
            // wrappers: a command that runs the one after its options
            if let Some(next) = self.wrapped(&words, k, &mut dirs) {
                // env NAME=value cmd
                k = assignments(&words, next, true, &mut assigns);
                continue;
            }
            effective = effective.or(Some(k));
            // runners: npx X, uv run X, python -m X …
            k = match call::runs_at(self.models, &words, k) {
                Some(call::Runs::Word(i)) => i,
                Some(call::Runs::Attached(at, len)) => detach(&mut words, at, len),
                None => break,
            };
        }
        let effective = effective.or(positions.last().copied());
        let moved = effective.and_then(|e| self.moves_to(&words, e, &dirs));
        let runs = match effective {
            Some(e) if moved.is_none() => {
                let from = positions.iter().filter(|&&p| p >= e);
                from.flat_map(|&p| self.runs(&words, p, input.as_deref(), stage)).collect()
            }
            _ => Vec::new(),
        };
        let leaves = effective.is_some_and(|e| builtins::LEAVE.contains(&name_of(&words[e].text)));
        self.touches(&words, &positions, &dirs);
        self.redirects(&redirects);
        self.out.commands.push(SimpleCommand {
            assigns,
            words,
            redirects,
            input,
            dirs: dirs.clone(),
            positions,
            stage,
            depth: self.depth,
            effective,
        });
        if leaves {
            return After { ok: Dirs::default(), failed: Dirs::default() };
        }
        let mut after = After { ok: moved.unwrap_or_else(|| self.dirs.clone()), failed: self.dirs.clone() };
        for (nested, scope) in runs {
            let saved = std::mem::replace(&mut self.dirs, dirs.clone());
            let ran = self.nested(scope, |w| match nested {
                Nested::Text(text) => w.script(&text),
                Nested::Words(words) => w.emit(Raw::words(words)),
            });
            self.dirs = saved;
            if scope == Scope::Same {
                after = ran;
            }
        }
        after
    }

    /// Where the command run by a wrapper at `k` is, past the wrapper's options and the words that say nothing more; the
    /// end of the words when it is given none, `None` when the word is no wrapper or runs no command (`command -v x` only
    /// looks a name up; `env -S '…'` runs a command line). A `<dir>` option moves `dirs`.
    fn wrapped(&self, words: &[Word], k: usize, dirs: &mut Dirs) -> Option<usize> {
        let model = self.models.get(name_of(&words[k].text)).filter(|m| m.subcommands.is_empty())?;
        let (options, operands) = (&model.options, &model.operands);
        if !operands.command() {
            return None;
        }
        let mut values = operands.values();
        for arg in args::tokens(words, k + 1, model) {
            match arg {
                Arg::Opt(o)
                    if [OptionKind::NoOp, OptionKind::Shell, OptionKind::ShellOperands]
                        .iter()
                        .any(|kind| o.is(options, *kind)) =>
                {
                    return None;
                }
                Arg::Opt(o) => {
                    values = values.saturating_sub(usize::from(o.is(options, OptionKind::FirstOperand)));
                    if o.is(options, OptionKind::Dir) {
                        let home = self.start.home.as_deref();
                        *dirs = dirs.map(|dir| o.value.map_or(Dir::Unknown, |v| chdir(dir, Some(v), home)));
                    }
                }
                Arg::End(_) => {}
                Arg::Positional(i) if values > 0 => values -= usize::from(words[i].text != "-"),
                Arg::Positional(i) => return Some(i),
            }
        }
        Some(words.len())
    }

    /// Where the command at `e` moves the shell when it is `cd`, `pushd` or `popd`.
    fn moves_to(&self, words: &[Word], e: usize, dirs: &Dirs) -> Option<Dirs> {
        let b = name_of(&words[e].text);
        // `pushd` alone, or given a place in the stack, goes back to a directory it kept
        let from_stack = || words.get(e + 1).is_none_or(|w| w.text.starts_with(['+', '-']));
        match b {
            builtins::POPD => return Some(Dirs::one(Dir::Unknown)),
            builtins::PUSHD if from_stack() => return Some(Dirs::one(Dir::Unknown)),
            builtins::PUSHD | builtins::CHDIR => {}
            _ => return None,
        }
        let target = words[e + 1..].iter().find(|w| !is_option(&w.text));
        Some(dirs.map(|dir| {
            let target = target.map(|w| self.expanded(w, dir));
            chdir(dir, target.as_deref(), self.start.home.as_deref())
        }))
    }

    /// The command lines the command at the position `p` runs besides the positions after it (04.99, 04.106): the one it
    /// is given, the text on its input when it is a shell given nothing to run, its `<shell>...` operands, the words
    /// nested in its arguments.
    fn runs(&self, words: &[Word], p: usize, input: Option<&str>, stage: Option<Stage>) -> Vec<(Nested, Scope)> {
        let Some(call) = Call::at(self.models, words, p) else {
            return Vec::new();
        };
        let rest = &words[call.rest.min(words.len())..];
        let mut out = Vec::new();
        match call::given(words, &call) {
            Given::Line(text) => out.push((Nested::Text(text), Scope::Own)),
            Given::Nothing if call.stdin() == Some(Stdin::Shell) => {
                let piped = || self.piped_into(stage?);
                out.extend(input.map(str::to_owned).or_else(piped).map(|t| (Nested::Text(t), Scope::Own)));
            }
            Given::Program | Given::Nothing => {}
        }
        if call.operands().shell() {
            out.push((Nested::Text(join_texts(rest)), Scope::Same));
        }
        out.extend(nested(rest, call.options()).map(|ws| (Nested::Words(ws.to_vec()), Scope::Own)));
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

/// The commands nested in `words` (`find . -exec rm {} ;`): those between a nesting option and the next word that ends
/// it, the empty ones left out.
fn nested<'a>(words: &'a [Word], options: &'a Options) -> impl Iterator<Item = &'a [Word]> {
    let after = options.of(OptionKind::Nested);
    let mut rest = words;
    std::iter::from_fn(move || {
        let start = rest.iter().position(|w| after.contains(&w.text))? + 1;
        let end = start + rest[start..].iter().position(|w| options.nested_ends().contains(&w.text))?;
        let found = &rest[start..end];
        rest = &rest[end + 1..];
        Some(found)
    })
    .filter(|ws| !ws.is_empty())
}

fn join_texts(ws: &[Word]) -> String {
    ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

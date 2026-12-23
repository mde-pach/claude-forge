//! The walk from tree-sitter-bash's tree to [`SimpleCommand`]s, following what runs (spec 04.98–04.101, 04.106).

mod redirect;
mod run;
mod word;

use std::cell::RefCell;
use std::path::PathBuf;

use tree_sitter::{Node, Parser};

use super::{Dir, Line, MAX_DEPTH, Redirect, Stage, Start, Word, lex};
use crate::model::CommandModels;

thread_local! {
    static PARSER: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

/// The tree of `text`, or `None` when tree-sitter cannot give one (the tokenizer then reads it).
fn tree(text: &str) -> Option<tree_sitter::Tree> {
    if brace_scan_overreads(text) {
        return None;
    }
    PARSER.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            let mut parser = Parser::new();
            parser.set_language(&tree_sitter_bash::LANGUAGE.into()).ok()?;
            *p = Some(parser);
        }
        p.as_mut()?.parse(text, None)
    })
}

/// tree-sitter-bash 0.25.1's scanner reads a brace range (`{1..2}`) with C `isdigit` on the code point after `{`
/// and its digits, and after `..` and its digits; past 255 that reads outside glibc's table and can crash
/// (tree-sitter/tree-sitter-bash#361, fix in #348). Such text is left to the tokenizer.
fn brace_scan_overreads(text: &str) -> bool {
    let wide = |c: Option<char>| c.is_some_and(|c| u32::from(c) > 0xFF);
    text.match_indices('{').any(|(i, _)| {
        let rest = text[i + 1..].trim_start_matches(|c: char| c.is_ascii_digit());
        wide(rest.chars().next())
            || rest
                .strip_prefix("..")
                .is_some_and(|r| wide(r.trim_start_matches(|c: char| c.is_ascii_digit()).chars().next()))
    })
}

pub(super) fn parse(text: &str, models: &CommandModels, start: &Start) -> Line {
    let from = forge_core::relpath::normalize_lexically(&start.cwd);
    let mut w = Walker {
        models,
        out: Line {
            text: text.to_owned(),
            commands: Vec::new(),
            variables: Vec::new(),
            listed: Vec::new(),
            syntax_error: false,
        },
        dir: Dir::Known(from.clone()),
        start: from,
        home: start.home.clone(),
        depth: 0,
        next_pipe: 0,
        pending: None,
        stage: None,
    };
    w.script(text);
    w.out
}

/// A command before its wrappers and runners are read.
pub(crate) struct Raw {
    pub(crate) assigns: Vec<(String, String)>,
    pub(crate) words: Vec<Word>,
    pub(crate) redirects: Vec<Redirect>,
    pub(crate) input: Option<String>,
    pub(crate) stage: Option<Stage>,
}

impl Raw {
    fn words(words: Vec<Word>) -> Raw {
        Raw { assigns: vec![], words, redirects: vec![], input: None, stage: None }
    }
}

/// Redirections and input waiting for the command of a redirected statement.
#[derive(Default)]
struct Pending {
    redirects: Vec<Redirect>,
    input: Option<String>,
}

/// How a nested script runs relative to its parent's directory.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// In its own process: a `cd` inside does not move later commands.
    Own,
    /// In the same shell (`eval`): a `cd` inside moves later commands.
    Same,
}

struct Walker<'m> {
    models: &'m CommandModels,
    out: Line,
    dir: Dir,
    /// Where the line starts running.
    start: PathBuf,
    home: Option<PathBuf>,
    depth: u32,
    next_pipe: u32,
    pending: Option<Pending>,
    /// The pipeline stage the next command built at this level is.
    stage: Option<Stage>,
}

impl Walker<'_> {
    /// Parses and walks a script: the line itself, or text a nested shell runs.
    fn script(&mut self, text: &str) {
        if self.depth > MAX_DEPTH {
            return;
        }
        match tree(text) {
            Some(t) if !t.root_node().has_error() => self.stmt(t.root_node(), text.as_bytes()),
            _ => {
                self.out.syntax_error |= self.depth == 0;
                self.fallback(text);
            }
        }
    }

    fn fallback(&mut self, text: &str) {
        let (raws, pipelines) = lex::split(text);
        let base = self.next_pipe;
        self.next_pipe += pipelines;
        for mut raw in raws {
            raw.stage = raw.stage.map(|s| Stage { pipeline: s.pipeline + base, index: s.index });
            self.emit(raw);
        }
    }

    /// Runs `f` as a nested script runs: one level deeper, with no pending redirection or stage; in `Scope::Own`
    /// its directory changes are dropped.
    fn nested<T>(&mut self, scope: Scope, f: impl FnOnce(&mut Self) -> T) -> T {
        let dir = self.dir.clone();
        let pending = self.pending.take();
        let stage = self.stage.take();
        self.depth += 1;
        let t = f(self);
        self.depth -= 1;
        self.stage = stage;
        self.pending = pending;
        if scope == Scope::Own {
            self.dir = dir;
        }
        t
    }

    fn stmt(&mut self, n: Node, src: &[u8]) {
        match n.kind() {
            "command" => self.command(n, src),
            "redirected_statement" => self.redirected(n, src),
            "pipeline" => self.pipeline(n, src),
            "subshell" | "command_substitution" | "process_substitution" => {
                self.nested(Scope::Own, |w| w.children(n, src));
            }
            "variable_assignment" => {
                let (name, value) = self.assignment(n, src);
                self.out.variables.push((name.clone(), value.clone()));
                let stage = self.stage.take();
                self.emit(Raw { assigns: vec![(name, value)], words: vec![], redirects: vec![], input: None, stage });
            }
            "declaration_command" | "unset_command" => self.declaration(n, src),
            "comment" | "heredoc_body" | "heredoc_start" | "heredoc_end" => {}
            // words in for lists, case values, test expressions: only their substitutions run
            "word" | "string" | "concatenation" | "raw_string" | "simple_expansion" | "expansion" | "number" => {
                let word = self.word(n, src);
                self.out.listed.push(word);
            }
            _ => self.children(n, src),
        }
    }

    fn children(&mut self, n: Node, src: &[u8]) {
        for k in named(n) {
            self.stmt(k, src);
        }
    }

    fn new_pipeline(&mut self) -> u32 {
        let id = self.next_pipe;
        self.next_pipe += 1;
        id
    }

    /// Walks `k` as `stage` of its pipeline (with the redirections pending, if any); `subshell`: its directory changes stay
    /// inside (each stage of a pipeline of several runs in a subshell).
    fn stage(&mut self, k: Node, src: &[u8], stage: Stage, subshell: bool) {
        let dir = self.dir.clone();
        self.stage = Some(stage);
        self.stmt(k, src);
        self.pending = None;
        self.stage = None;
        if subshell {
            self.dir = dir;
        }
    }

    fn pipeline(&mut self, n: Node, src: &[u8]) {
        let id = self.new_pipeline();
        let mut c = n.walk();
        let stages: Vec<Node> = n.named_children(&mut c).filter(|k| k.kind() != "comment").collect();
        let several = stages.len() > 1;
        for (i, k) in stages.into_iter().enumerate() {
            self.stage(k, src, Stage { pipeline: id, index: index(i) }, several);
        }
    }

    fn assignment(&mut self, n: Node, src: &[u8]) -> (String, String) {
        let name = n.child_by_field_name("name").map(|k| text(k, src).to_owned()).unwrap_or_default();
        let value = n.child_by_field_name("value").map(|k| self.word(k, src).text).unwrap_or_default();
        (name, value)
    }

    /// `export` / `declare` / `local` / `readonly` / `typeset` / `unset`: a command whose words are its arguments,
    /// assignments included as `NAME=value`.
    fn declaration(&mut self, n: Node, src: &[u8]) {
        let mut words = Vec::new();
        let mut assigns = Vec::new();
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            if !k.is_named() {
                words.push(Word::plain(text(k, src)));
                continue;
            }
            match k.kind() {
                "variable_assignment" => {
                    let (name, value) = self.assignment(k, src);
                    words.push(Word::plain(format!("{name}={value}")));
                    assigns.push((name, value));
                }
                "comment" => {}
                _ => {
                    let w = self.word(k, src);
                    words.push(w);
                }
            }
        }
        let stage = self.stage.take();
        let pending = self.pending.take().unwrap_or_default();
        self.out.variables.extend(assigns.iter().cloned());
        self.emit(Raw { assigns: vec![], words, redirects: pending.redirects, input: pending.input, stage });
    }

    fn command(&mut self, n: Node, src: &[u8]) {
        let stage = self.stage.take();
        let pending = self.pending.take().unwrap_or_default();
        let mut assigns = Vec::new();
        let mut words = Vec::new();
        let mut redirects = pending.redirects;
        let mut input = pending.input;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            let field = n.field_name_for_child(i);
            match k.kind() {
                "variable_assignment" => assigns.push(self.assignment(k, src)),
                "command_name" => {
                    let mut w = Word::default();
                    for x in named(k) {
                        let p = self.word(x, src);
                        w.text.push_str(&p.text);
                        w.quoted |= p.quoted;
                        w.dynamic |= p.dynamic;
                    }
                    words.push(w);
                }
                "file_redirect" => redirects.push(self.file_redirect(k, src)),
                "herestring_redirect" => input = Some(self.herestring(k, src)),
                "comment" => {}
                _ if k.is_named() => {
                    let w = self.word(k, src);
                    words.push(w);
                }
                // `==`, `=~` and `$` arguments are anonymous nodes
                _ if field == Some("argument") => words.push(Word::plain(text(k, src))),
                _ => {}
            }
        }
        self.emit(Raw { assigns, words, redirects, input, stage });
    }
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn named(n: Node<'_>) -> Vec<Node<'_>> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

fn text<'a>(n: Node, src: &'a [u8]) -> &'a str {
    slice(src, n.start_byte(), n.end_byte())
}

fn slice(src: &[u8], a: usize, b: usize) -> &str {
    src.get(a..b).and_then(|s| std::str::from_utf8(s).ok()).unwrap_or("")
}

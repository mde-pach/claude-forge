//! The walk from tree-sitter-bash's tree to [`SimpleCommand`]s, following what runs (spec 04.98–04.101, 04.106).

use std::cell::RefCell;
use std::path::PathBuf;

use tree_sitter::{Node, Parser};

use super::call;
use super::{
    Dir, Line, MAX_DEPTH, Reading, Redirect, SimpleCommand, Stage, Start, Word, basename, builtins,
    chdir, is_assignment, is_option, lex, normalize,
};
use crate::model::{CommandModels, Interprets, Operand, ScriptFiles, joined};

thread_local! {
    static PARSER: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

/// The tree of `text`, or `None` when tree-sitter cannot give one (the tokenizer then reads it).
fn tree(text: &str) -> Option<tree_sitter::Tree> {
    PARSER.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            let mut parser = Parser::new();
            parser
                .set_language(&tree_sitter_bash::LANGUAGE.into())
                .ok()?;
            *p = Some(parser);
        }
        p.as_mut()?.parse(text, None)
    })
}

pub(super) fn parse(text: &str, models: &CommandModels, start: &Start) -> Line {
    let mut w = Walker {
        models,
        out: Line {
            text: text.to_owned(),
            commands: Vec::new(),
            reading: Reading::Grammar,
            variables: Vec::new(),
        },
        dir: Dir::Known(normalize(&start.cwd)),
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
        Raw {
            assigns: vec![],
            words,
            redirects: vec![],
            input: None,
            stage: None,
        }
    }
}

/// Redirections and input waiting for the command of a redirected statement.
#[derive(Default)]
struct Pending {
    redirects: Vec<Redirect>,
    input: Option<String>,
}

/// Where a heredoc's parts go.
struct HeredocParts<'t, 'p> {
    pending: &'p mut Pending,
    continuation: &'p mut Vec<Node<'t>>,
    right: &'p mut Vec<Node<'t>>,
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
            _ => self.fallback(text),
        }
    }

    fn fallback(&mut self, text: &str) {
        self.out.reading = Reading::Tokenizer;
        let (raws, pipelines) = lex::split(text);
        let base = self.next_pipe;
        self.next_pipe += pipelines;
        for mut raw in raws {
            raw.stage = raw.stage.map(|s| Stage {
                pipeline: s.pipeline + base,
                index: s.index,
            });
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
                self.emit(Raw {
                    assigns: vec![(name, value)],
                    words: vec![],
                    redirects: vec![],
                    input: None,
                    stage,
                });
            }
            "declaration_command" | "unset_command" => self.declaration(n, src),
            "comment" | "heredoc_body" | "heredoc_start" | "heredoc_end" => {}
            // words in for lists, case values, test expressions: only their substitutions run
            "word" | "string" | "concatenation" | "raw_string" | "simple_expansion"
            | "expansion" | "number" => {
                self.word(n, src);
            }
            _ => self.children(n, src),
        }
    }

    fn children(&mut self, n: Node, src: &[u8]) {
        let mut c = n.walk();
        let kids: Vec<Node> = n.named_children(&mut c).collect();
        for k in kids {
            self.stmt(k, src);
        }
    }

    fn new_pipeline(&mut self) -> u32 {
        let id = self.next_pipe;
        self.next_pipe += 1;
        id
    }

    fn pipeline(&mut self, n: Node, src: &[u8]) {
        let id = self.new_pipeline();
        let mut c = n.walk();
        let stages: Vec<Node> = n
            .named_children(&mut c)
            .filter(|k| k.kind() != "comment")
            .collect();
        let several = stages.len() > 1;
        for (i, k) in stages.into_iter().enumerate() {
            let dir = self.dir.clone();
            self.stage = Some(Stage {
                pipeline: id,
                index: index(i),
            });
            self.stmt(k, src);
            self.stage = None;
            // each stage of a pipeline runs in a subshell
            if several {
                self.dir = dir;
            }
        }
    }

    fn redirected(&mut self, n: Node, src: &[u8]) {
        let mut pending = Pending::default();
        let mut continuation: Vec<Node> = Vec::new();
        let mut right: Vec<Node> = Vec::new();
        let mut body = None;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match n.field_name_for_child(i) {
                Some("body") => body = Some(k),
                Some("redirect") => match k.kind() {
                    "heredoc_redirect" => self.heredoc(
                        k,
                        src,
                        &mut HeredocParts {
                            pending: &mut pending,
                            continuation: &mut continuation,
                            right: &mut right,
                        },
                    ),
                    "herestring_redirect" => pending.input = Some(self.herestring(k, src)),
                    _ => pending.redirects.push(self.file_redirect(k, src)),
                },
                _ => {
                    if k.kind() == "herestring_redirect" {
                        pending.input = Some(self.herestring(k, src));
                    }
                }
            }
        }
        let Some(body) = body else { return };
        // a heredoc piped on (`cat <<EOF | sh`): the body command is the pipeline's first stage
        let pipe = if continuation.is_empty() {
            None
        } else {
            Some(self.new_pipeline())
        };
        self.body_with(body, src, pending, pipe);
        if let Some(id) = pipe {
            for (i, k) in continuation.into_iter().enumerate() {
                let dir = self.dir.clone();
                self.stage = Some(Stage {
                    pipeline: id,
                    index: index(i) + 1,
                });
                self.stmt(k, src);
                self.stage = None;
                self.dir = dir;
            }
        }
        for k in right {
            self.stmt(k, src);
        }
    }

    /// Walks the body of a redirected statement, its redirections and input going to the command they apply to:
    /// the command itself, a pipeline's last stage, or (tree-sitter attaches them to a whole `a && b <<EOF` list)
    /// the list's last command.
    fn body_with(&mut self, body: Node, src: &[u8], pending: Pending, pipe: Option<u32>) {
        match body.kind() {
            "command" => {
                self.pending = Some(pending);
                if let Some(id) = pipe {
                    self.stage = Some(Stage {
                        pipeline: id,
                        index: 0,
                    });
                }
                self.command(body, src);
                self.pending = None;
            }
            "pipeline" => {
                let id = self.new_pipeline();
                let mut c = body.walk();
                let stages: Vec<Node> = body.named_children(&mut c).collect();
                let last = stages.len().saturating_sub(1);
                let mut pending = Some(pending);
                for (i, k) in stages.into_iter().enumerate() {
                    let dir = self.dir.clone();
                    self.stage = Some(Stage {
                        pipeline: id,
                        index: index(i),
                    });
                    if i == last && k.kind() == "command" {
                        self.pending = pending.take();
                    }
                    self.stmt(k, src);
                    self.pending = None;
                    self.stage = None;
                    self.dir = dir;
                }
            }
            "list" => {
                let mut c = body.walk();
                let kids: Vec<Node> = body.named_children(&mut c).collect();
                if let Some((last, init)) = kids.split_last() {
                    for k in init {
                        self.stmt(*k, src);
                    }
                    self.body_with(*last, src, pending, pipe);
                }
            }
            _ => self.stmt(body, src),
        }
    }

    fn heredoc<'t>(&mut self, n: Node<'t>, src: &[u8], parts: &mut HeredocParts<'t, '_>) {
        let HeredocParts {
            pending,
            continuation,
            right,
        } = parts;
        let mut strip_tabs = false;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match (n.field_name_for_child(i), k.kind()) {
                (_, "<<-") => strip_tabs = true,
                (_, "heredoc_body") => {
                    let body = text(k, src);
                    pending.input = Some(if strip_tabs {
                        body.lines()
                            .map(|l| l.trim_start_matches('\t'))
                            .collect::<Vec<_>>()
                            .join("\n")
                    } else {
                        body.to_owned()
                    });
                }
                (Some("redirect"), _) => pending.redirects.push(self.file_redirect(k, src)),
                (Some("right"), _) => right.push(k),
                (_, "pipeline") => {
                    let mut c = k.walk();
                    continuation.extend(k.named_children(&mut c));
                }
                // a command after the delimiter word on the same line (`<<EOF; ls`)
                (None, kind) if k.is_named() && !kind.starts_with("heredoc") => right.push(k),
                _ => {}
            }
        }
    }

    fn herestring(&mut self, n: Node, src: &[u8]) -> String {
        let mut c = n.walk();
        let kids: Vec<Node> = n.named_children(&mut c).collect();
        let mut out = String::new();
        for k in kids {
            if k.kind() != "file_descriptor" {
                out.push_str(&self.word(k, src).text);
            }
        }
        out
    }

    fn file_redirect(&mut self, n: Node, src: &[u8]) -> Redirect {
        let mut op = String::new();
        let mut target: Option<Word> = None;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match n.field_name_for_child(i) {
                Some("descriptor") => op.insert_str(0, text(k, src)),
                Some("destination") => {
                    let w = self.word(k, src);
                    match target.as_mut() {
                        None => target = Some(w),
                        Some(t) => t.text.push_str(&w.text),
                    }
                }
                _ if !k.is_named() => op.push_str(text(k, src)),
                _ => {}
            }
        }
        Redirect {
            op,
            target: target.unwrap_or_default(),
        }
    }

    fn assignment(&mut self, n: Node, src: &[u8]) -> (String, String) {
        let name = n
            .child_by_field_name("name")
            .map(|k| text(k, src).to_owned())
            .unwrap_or_default();
        let value = n
            .child_by_field_name("value")
            .map(|k| self.word(k, src).text)
            .unwrap_or_default();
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
        self.emit(Raw {
            assigns: vec![],
            words,
            redirects: pending.redirects,
            input: pending.input,
            stage,
        });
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
                    let mut c = k.walk();
                    let inner: Vec<Node> = k.named_children(&mut c).collect();
                    let mut w = Word::default();
                    for x in inner {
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
        self.emit(Raw {
            assigns,
            words,
            redirects,
            input,
            stage,
        });
    }

    /// A word: its text without quotes; the substitutions in it are walked as commands.
    fn word(&mut self, n: Node, src: &[u8]) -> Word {
        let mut w = Word::default();
        self.word_parts(n, src, &mut w);
        w
    }

    fn word_parts(&mut self, n: Node, src: &[u8], w: &mut Word) {
        let t = text(n, src);
        match n.kind() {
            "word" | "extglob_pattern" | "regex" | "variable_name" => {
                w.text.push_str(&unescape_bare(t));
                if t.contains('$') || t.contains('`') {
                    w.dynamic = true;
                }
            }
            "raw_string" => {
                w.quoted = true;
                w.text.push_str(strip(t, 1, 1));
            }
            "ansi_c_string" => {
                w.quoted = true;
                w.text.push_str(&unescape_ansi(strip(t, 2, 1)));
            }
            "string" | "translated_string" => {
                w.quoted = true;
                let inner = if n.kind() == "string" {
                    strip(t, 1, 1)
                } else {
                    strip(t, 2, 1)
                };
                w.text.push_str(&unescape_dquoted(inner));
                let mut c = n.walk();
                let kids: Vec<Node> = n.named_children(&mut c).collect();
                for k in kids {
                    match k.kind() {
                        "string_content" => {}
                        "command_substitution" | "process_substitution" => {
                            w.dynamic = true;
                            self.nested(Scope::Own, |s| s.children(k, src));
                        }
                        _ => {
                            w.dynamic = true;
                            self.substitutions_in(k, src);
                        }
                    }
                }
            }
            "simple_expansion" | "expansion" | "arithmetic_expansion" => {
                w.dynamic = true;
                w.text.push_str(t);
                self.substitutions_in(n, src);
            }
            "command_substitution" | "process_substitution" => {
                w.dynamic = true;
                w.text.push_str(t);
                self.nested(Scope::Own, |s| s.children(n, src));
            }
            "concatenation" => {
                let mut last = n.start_byte();
                for i in 0..n.child_count() {
                    let Some(k) = n.child(i) else { continue };
                    if k.start_byte() > last {
                        w.text
                            .push_str(&unescape_bare(slice(src, last, k.start_byte())));
                    }
                    if k.is_named() {
                        self.word_parts(k, src, w);
                    } else {
                        w.text.push_str(&unescape_bare(text(k, src)));
                    }
                    last = k.end_byte();
                }
                if n.end_byte() > last {
                    w.text
                        .push_str(&unescape_bare(slice(src, last, n.end_byte())));
                }
            }
            _ => {
                w.text.push_str(t);
                if t.contains('$') || t.contains('`') {
                    w.dynamic = true;
                }
                self.substitutions_in(n, src);
            }
        }
    }

    /// Walks the command substitutions anywhere below `n`.
    fn substitutions_in(&mut self, n: Node, src: &[u8]) {
        let mut c = n.walk();
        let kids: Vec<Node> = n.named_children(&mut c).collect();
        for k in kids {
            match k.kind() {
                "command_substitution" | "process_substitution" => {
                    self.nested(Scope::Own, |s| s.children(k, src))
                }
                _ => self.substitutions_in(k, src),
            }
        }
    }

    /// Reads a command's wrappers and runners, follows what it runs, and records it.
    fn emit(&mut self, raw: Raw) {
        let Raw {
            mut assigns,
            words,
            redirects,
            input,
            stage,
        } = raw;
        let n = words.len();
        let mut dir = self.dir.clone();
        let mut positions = Vec::new();
        let mut k = 0;
        // the tokenizer leaves assignments among the words
        while k < n && is_assignment(&words[k].text) && !words[k].quoted {
            let (a, b) = words[k].text.split_once('=').unwrap_or_default();
            assigns.push((a.to_owned(), b.to_owned()));
            k += 1;
        }
        let mut nested_script: Option<(String, Scope)> = None;
        let mut nested_words: Vec<Vec<Word>> = Vec::new();
        'wrappers: while k < n {
            positions.push(k);
            // a command that runs the one after its options (its model's `wrapper`)
            let Some(wrap) = self
                .models
                .get(basename(&words[k].text))
                .and_then(|m| m.wrapper.as_ref())
            else {
                break;
            };
            // `command -v x` only looks a name up
            if words
                .get(k + 1)
                .is_some_and(|w| wrap.lookup.contains(&w.text))
            {
                break;
            }
            k += 1;
            while k < n && is_option(&words[k].text) {
                let o = words[k].text.as_str();
                if o == "--" {
                    k += 1;
                    break;
                }
                if wrap.split.iter().any(|x| x == o) {
                    nested_script = Some((join_texts(&words[k + 1..]), Scope::Own));
                    break 'wrappers;
                }
                if let Some(first) = joined(&wrap.split, o) {
                    let mut s = first.to_owned();
                    for w in &words[k + 1..] {
                        s.push(' ');
                        s.push_str(&w.text);
                    }
                    nested_script = Some((s, Scope::Own));
                    break 'wrappers;
                }
                let is_chdir = wrap.chdir.iter().any(|x| x == o);
                if is_chdir {
                    dir = match words.get(k + 1) {
                        Some(w) => chdir(&dir, w, self.home.as_deref()),
                        None => Dir::Unknown,
                    };
                } else if let Some(t) = joined(&wrap.chdir, o) {
                    dir = chdir(&dir, &Word::plain(t), self.home.as_deref());
                }
                if is_chdir || wrap.value.iter().any(|x| x == o) {
                    k += 1;
                }
                k += 1;
            }
            // env NAME=value cmd
            while k < n && is_assignment(&words[k].text) {
                let (a, v) = words[k].text.split_once('=').unwrap_or_default();
                assigns.push((a.to_owned(), v.to_owned()));
                k += 1;
            }
            if wrap.operand == Operand::One && k < n {
                k += 1;
            }
        }
        if positions.last().is_some_and(|&s| s >= n) {
            positions.pop();
        }
        let effective = positions.last().copied().filter(|&s| s < n);
        // runners: npx X, uv run X, python -m X …
        if let Some(mut e) = effective {
            while let Some(i) = call::runs_at(self.models, &words, e) {
                if i >= n || positions.contains(&i) {
                    break;
                }
                positions.push(i);
                e = i;
            }
        }
        let mut cd_to: Option<Dir> = None;
        let mut shell_input = false;
        if nested_script.is_none()
            && let Some(e) = effective
        {
            let b = basename(&words[e].text);
            if builtins::CHDIR.contains(&b) {
                let target = words[e + 1..].iter().find(|w| !is_option(&w.text));
                cd_to = Some(match target {
                    Some(w) => chdir(&dir, w, self.home.as_deref()),
                    None => self.home.clone().map_or(Dir::Unknown, Dir::Known),
                });
            } else if b == builtins::POPD {
                cd_to = Some(Dir::Unknown);
            } else {
                match self.shell_reading(&words, e) {
                    ShellReads::Script(s, scope) => nested_script = Some((s, scope)),
                    ShellReads::Input => shell_input = true,
                    ShellReads::Nothing => {}
                }
            }
            // a model's `nested` forms: the words after one of `after` up to one of `until` run
            // (`find . -exec rm {} \;`)
            if let Some(nested) = self.models.get(b).and_then(|m| m.nested.as_ref()) {
                let mut j = e + 1;
                while j < n {
                    if nested.after.contains(&words[j].text)
                        && let Some(end) = (j + 1..n).find(|&o| nested.until.contains(&words[o].text))
                    {
                        if end > j + 1 {
                            nested_words.push(words[j + 1..end].to_vec());
                        }
                        j = end;
                    }
                    j += 1;
                }
            }
        }
        // what a shell reads on its input: a heredoc, a here-string, or text piped in
        if shell_input {
            if let Some(text) = &input {
                nested_script = Some((text.clone(), Scope::Own));
            } else if let Some(s) = stage.filter(|s| s.index > 0)
                && let Some(prev) = self.out.commands.iter().rev().find(|c| {
                    c.stage
                        == Some(Stage {
                            pipeline: s.pipeline,
                            index: s.index - 1,
                        })
                })
            {
                nested_script = piped_text(prev).map(|t| (t, Scope::Own));
            }
        }
        let cmd = SimpleCommand {
            assigns,
            words,
            redirects,
            input,
            dir: dir.clone(),
            positions,
            stage,
            depth: self.depth,
            effective,
        };
        self.out.commands.push(cmd);
        if let Some((script, scope)) = nested_script {
            let saved = std::mem::replace(&mut self.dir, dir.clone());
            self.nested(scope, |w| w.script(&script));
            if scope == Scope::Own {
                self.dir = saved;
            }
        }
        for ws in nested_words {
            let saved = std::mem::replace(&mut self.dir, dir.clone());
            self.nested(Scope::Own, |w| w.emit(Raw::words(ws)));
            self.dir = saved;
        }
        if let Some(d) = cd_to {
            self.dir = d;
        }
    }

    /// What the command at `e` runs as a nested command line, as its model's `shell` and `interprets` say (04.106).
    fn shell_reading(&self, words: &[Word], e: usize) -> ShellReads {
        let Some(model) = self.models.get(basename(&words[e].text)) else {
            return ShellReads::Nothing;
        };
        let input = match model.interprets {
            Some(Interprets::Argument) => {
                return ShellReads::Script(join_texts(&words[e + 1..]), Scope::Same);
            }
            Some(Interprets::Stdin) => ShellReads::Input,
            None => ShellReads::Nothing,
        };
        let Some(sh) = &model.shell else {
            return input;
        };
        let from = if sh.applets.is_empty() {
            e + 1
        } else if words
            .get(e + 1)
            .is_some_and(|w| sh.applets.contains(&w.text))
        {
            e + 2
        } else {
            return ShellReads::Nothing;
        };
        let value_options = model.stdin.as_ref().map_or(&[][..], |s| s.value.as_slice());
        let shorts: Vec<char> = sh
            .script
            .iter()
            .filter(|o| !o.starts_with("--"))
            .filter_map(|o| o.strip_prefix('-').and_then(|l| l.chars().next()))
            .collect();
        let mut j = from;
        while j < words.len() {
            let o = words[j].text.as_str();
            if o == "--" {
                j += 1;
                continue;
            }
            if let Some(long) = o.strip_prefix("--") {
                if sh.script.iter().any(|s| s == o) {
                    return words.get(j + 1).map_or(ShellReads::Nothing, |s| {
                        ShellReads::Script(s.text.clone(), Scope::Own)
                    });
                }
                if let Some((name, v)) = long.split_once('=')
                    && sh.script.iter().any(|s| s.strip_prefix("--") == Some(name))
                {
                    return ShellReads::Script(v.to_owned(), Scope::Own);
                }
                j += if value_options.iter().any(|x| x == o) {
                    2
                } else {
                    1
                };
                continue;
            }
            if (o.starts_with('-') || o.starts_with('+')) && o.len() > 1 {
                let letters = &o[1..];
                if o.starts_with('-')
                    && letters.chars().all(|c| c.is_ascii_alphabetic())
                    && letters.chars().any(|c| shorts.contains(&c))
                {
                    return words.get(j + 1).map_or(ShellReads::Nothing, |s| {
                        ShellReads::Script(s.text.clone(), Scope::Own)
                    });
                }
                j += if value_options.iter().any(|x| x == o) {
                    2
                } else {
                    1
                };
                continue;
            }
            // a positional word: a script file, or the shell's arguments
            return match sh.files {
                ScriptFiles::Run => ShellReads::Nothing,
                ScriptFiles::None => input,
            };
        }
        input
    }
}

/// What a shell command runs.
enum ShellReads {
    /// This text (a script option's value, or the arguments of a command that interprets them), run in this scope.
    Script(String, Scope),
    /// What it reads on its input (`interprets: stdin`).
    Input,
    /// Nothing the line holds (a script file, or not a shell).
    Nothing,
}

/// The text a pipeline stage writes, when the line holds it: a command fed a heredoc or here-string and given no
/// argument passes it on (`cat <<EOF | sh`); `echo` prints its arguments.
fn piped_text(prev: &SimpleCommand) -> Option<String> {
    let pe = prev.effective()?;
    if prev.name_at(pe) == builtins::ECHO {
        let args: Vec<&str> = prev.words[pe + 1..]
            .iter()
            .map(|w| w.text.as_str())
            .skip_while(|w| w.starts_with('-'))
            .collect();
        return Some(args.join(" "));
    }
    if prev.words.len() == pe + 1 {
        return prev.input.clone();
    }
    None
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn join_texts(ws: &[Word]) -> String {
    ws.iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn text<'a>(n: Node, src: &'a [u8]) -> &'a str {
    slice(src, n.start_byte(), n.end_byte())
}

fn slice(src: &[u8], a: usize, b: usize) -> &str {
    src.get(a..b)
        .and_then(|s| std::str::from_utf8(s).ok())
        .unwrap_or("")
}

fn strip(s: &str, front: usize, back: usize) -> &str {
    if s.len() >= front + back {
        s.get(front..s.len() - back).unwrap_or(s)
    } else {
        s
    }
}

/// An unquoted word: `\x` is `x`, a backslash-newline is nothing.
fn unescape_bare(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        if c == '\\' {
            match cs.next() {
                Some('\n') | None => {}
                Some(d) => out.push(d),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Inside double quotes, a backslash escapes only `$`, `` ` ``, `"`, `\` and newline.
fn unescape_dquoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.peek().copied() {
            Some(d @ ('$' | '`' | '"' | '\\')) => {
                cs.next();
                out.push(d);
            }
            Some('\n') => {
                cs.next();
            }
            _ => out.push('\\'),
        }
    }
    out
}

/// `$'…'`: the C escapes that matter here.
fn unescape_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('e' | 'E') => out.push('\u{1b}'),
            Some(d) => out.push(d),
            None => {}
        }
    }
    out
}

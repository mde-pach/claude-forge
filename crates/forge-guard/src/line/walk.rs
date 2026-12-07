//! The walk from tree-sitter-bash's tree to [`SimpleCommand`]s, following what runs (spec 04.98–04.101, 04.106).

use std::cell::RefCell;
use std::path::PathBuf;

use tree_sitter::{Node, Parser};

use super::args::{self, Arg};
use super::call;
use super::{
    Dir, Line, MAX_DEPTH, Reading, Redirect, SimpleCommand, Stage, Start, Word, basename, builtins, chdir,
    is_assignment, is_option, lex,
};
use crate::model::{CommandModels, OptionClass, Options, Runs};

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
    let mut w = Walker {
        models,
        out: Line { text: text.to_owned(), commands: Vec::new(), reading: Reading::Grammar, variables: Vec::new() },
        dir: Dir::Known(forge_core::relpath::normalize_lexically(&start.cwd)),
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
                        &mut HeredocParts { pending: &mut pending, continuation: &mut continuation, right: &mut right },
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
        let pipe = if continuation.is_empty() { None } else { Some(self.new_pipeline()) };
        self.body_with(body, src, pending, pipe);
        if let Some(id) = pipe {
            for (i, k) in continuation.into_iter().enumerate() {
                self.stage(k, src, Stage { pipeline: id, index: index(i) + 1 }, true);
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
                    self.stage = Some(Stage { pipeline: id, index: 0 });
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
                    if i == last && k.kind() == "command" {
                        self.pending = pending.take();
                    }
                    self.stage(k, src, Stage { pipeline: id, index: index(i) }, true);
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
        let HeredocParts { pending, continuation, right } = parts;
        let mut strip_tabs = false;
        for i in 0..n.child_count() {
            let Some(k) = n.child(i) else { continue };
            match (n.field_name_for_child(i), k.kind()) {
                (_, "<<-") => strip_tabs = true,
                (_, "heredoc_body") => {
                    let body = text(k, src);
                    pending.input = Some(if strip_tabs {
                        body.lines().map(|l| l.trim_start_matches('\t')).collect::<Vec<_>>().join("\n")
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
        Redirect { op, target: target.unwrap_or_default() }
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
        self.emit(Raw { assigns, words, redirects, input, stage });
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
                let inner = if n.kind() == "string" { strip(t, 1, 1) } else { strip(t, 2, 1) };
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
                        w.text.push_str(&unescape_bare(slice(src, last, k.start_byte())));
                    }
                    if k.is_named() {
                        self.word_parts(k, src, w);
                    } else {
                        w.text.push_str(&unescape_bare(text(k, src)));
                    }
                    last = k.end_byte();
                }
                if n.end_byte() > last {
                    w.text.push_str(&unescape_bare(slice(src, last, n.end_byte())));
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
                "command_substitution" | "process_substitution" => self.nested(Scope::Own, |s| s.children(k, src)),
                _ => self.substitutions_in(k, src),
            }
        }
    }

    /// Reads a command's wrappers and runners, records it, and walks the command lines it runs.
    fn emit(&mut self, raw: Raw) {
        let Raw { mut assigns, words, redirects, input, stage } = raw;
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
        // wrappers: a command that runs the one after its options
        while k < n {
            positions.push(k);
            let Some((options, wrap)) =
                self.models.get(basename(&words[k].text)).and_then(|m| Some((&m.options, m.wrapper?)))
            else {
                break;
            };
            let mut next = k + 1;
            let mut runs_none = false;
            for arg in args::tokens(&words, k + 1, options) {
                match arg {
                    // `command -v x` only looks a name up; `env -S '…'` runs a command line (its `runs`)
                    Arg::Opt(o) if (o.at == k + 1 && options.is(OptionClass::Lookup, o.name)) => runs_none = true,
                    Arg::Opt(o) if options.is(OptionClass::Split, o.name) => runs_none = true,
                    Arg::Opt(o) => {
                        if options.is(OptionClass::Dir, o.name) {
                            dir = o.value.map_or(Dir::Unknown, |v| chdir(&dir, &Word::plain(v), self.home.as_deref()));
                        }
                        next = o.next;
                        continue;
                    }
                    Arg::End(i) => next = i + 1,
                    Arg::Positional(i) => next = i,
                }
                break;
            }
            if runs_none {
                break;
            }
            k = next;
            // env NAME=value cmd
            while k < n && is_assignment(&words[k].text) {
                let (a, v) = words[k].text.split_once('=').unwrap_or_default();
                assigns.push((a.to_owned(), v.to_owned()));
                k += 1;
            }
            if wrap.operand && k < n {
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
        let mut runs = Vec::new();
        if let Some(e) = effective {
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
                runs = self.runs(&words, e, input.as_deref(), stage);
            }
        }
        self.out.commands.push(SimpleCommand {
            assigns,
            words,
            redirects,
            input,
            dir: dir.clone(),
            positions,
            stage,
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
                        Given::File if *files => reads_input = false,
                        Given::File | Given::Nothing => {}
                    }
                }
                Runs::Input if reads_input => {
                    let text = input.map(str::to_owned).or_else(|| self.piped_into(stage?));
                    out.extend(text.map(|t| (Nested::Text(t), Scope::Own)));
                }
                Runs::Input => {}
                Runs::Arguments => out.push((Nested::Text(join_texts(&words[e + 1..])), Scope::Same)),
                Runs::Between { after, until } => {
                    let mut j = e + 1;
                    while j < words.len() {
                        if after.contains(&words[j].text)
                            && let Some(end) = (j + 1..words.len()).find(|&o| until.contains(&words[o].text))
                        {
                            if end > j + 1 {
                                out.push((Nested::Words(words[j + 1..end].to_vec()), Scope::Own));
                            }
                            j = end;
                        }
                        j += 1;
                    }
                }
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
            Arg::Opt(o) if options.is(OptionClass::Split, o.name) => {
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
            prev.words[pe + 1..].iter().map(|w| w.text.as_str()).skip_while(|w| w.starts_with('-')).collect();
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
    ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn text<'a>(n: Node, src: &'a [u8]) -> &'a str {
    slice(src, n.start_byte(), n.end_byte())
}

fn slice(src: &[u8], a: usize, b: usize) -> &str {
    src.get(a..b).and_then(|s| std::str::from_utf8(s).ok()).unwrap_or("")
}

fn strip(s: &str, front: usize, back: usize) -> &str {
    if s.len() >= front + back { s.get(front..s.len() - back).unwrap_or(s) } else { s }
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

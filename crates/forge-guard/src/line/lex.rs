//! The plain tokenizer used when tree-sitter finds a syntax error (spec 04.108). Commands end at `;`, `&`, `&&`, `||`, `|`, `|&`, newlines, `(`, `)`,
//! backticks and `$(`; single and double quotes and backslashes are honoured (an unterminated
//! quote runs to the end); `#` at a word start begins a comment; redirections take their
//! target; heredoc bodies (`<<EOF`, `<<-EOF`, quoted delimiters) and here-strings become the
//! command's input. Inside double quotes, `$(…)` stays text.

use super::quote::{unescape_ansi, unescape_dquoted};
use super::walk::Raw;
use super::{Redirect, Stage, Word};

/// The commands of `text`, and how many pipeline ids they use (from 0).
pub(crate) fn split(text: &str) -> (Vec<Raw>, u32) {
    let mut lx = Lexer { cs: text.chars().collect(), ..Lexer::default() };
    lx.run();
    (lx.out, lx.pipelines)
}

#[derive(Default)]
struct Lexer {
    out: Vec<Raw>,
    pipelines: u32,
    words: Vec<Word>,
    redirects: Vec<Redirect>,
    input: Option<String>,
    word: Word,
    in_word: bool,
    /// The next word is a redirection's target (its operator), or a here-string.
    target_of: Option<String>,
    /// Heredocs declared on the current line: (delimiter, strip tabs, command index).
    heredocs: Vec<(String, bool, usize)>,
    /// The pipeline stage the current command is.
    pipe: Option<Stage>,
    /// The text, and the position in it.
    cs: Vec<char>,
    i: usize,
}

impl Lexer {
    fn end_word(&mut self) {
        if !self.in_word {
            return;
        }
        let w = std::mem::take(&mut self.word);
        self.in_word = false;
        match self.target_of.take() {
            Some(op) if op == "<<<" => self.input = Some(w.text),
            Some(op) => self.redirects.push(Redirect { op, target: w }),
            None => self.words.push(w),
        }
    }

    /// Ends the current command; `piped`: the next one reads its output.
    fn end_command(&mut self, piped: bool) {
        self.end_word();
        self.target_of = None;
        let pipe = if piped {
            Some(self.pipe.unwrap_or_else(|| {
                self.pipelines += 1;
                Stage { pipeline: self.pipelines - 1, index: 0 }
            }))
        } else {
            self.pipe
        };
        if !self.words.is_empty() || !self.redirects.is_empty() {
            self.out.push(Raw {
                assigns: vec![],
                words: std::mem::take(&mut self.words),
                redirects: std::mem::take(&mut self.redirects),
                input: self.input.take(),
                stage: pipe,
            });
        } else {
            self.input = None;
        }
        self.pipe = if piped { pipe.map(|s| Stage { pipeline: s.pipeline, index: s.index + 1 }) } else { None };
    }

    fn push(&mut self, c: char) {
        self.word.text.push(c);
        self.in_word = true;
    }

    fn run(&mut self) {
        while self.i < self.cs.len() {
            self.plain();
        }
        self.end_command(false);
    }

    /// The character `k` places ahead, `\0` past the end.
    fn at(&self, k: usize) -> char {
        self.cs.get(self.i + k).copied().unwrap_or('\0')
    }

    /// Where the current line ends: its newline, or the end of the text.
    fn line_end(&self) -> usize {
        self.cs[self.i..].iter().position(|&c| c == '\n').map_or(self.cs.len(), |p| self.i + p)
    }

    /// After an opening quote: the text up to `close` (or the end), its backslashes read when it `escapes`.
    fn quoted(&mut self, close: char, escapes: bool) {
        let mut raw = String::new();
        let mut dynamic = false;
        while self.i < self.cs.len() {
            let (c, nx) = (self.at(0), self.at(1));
            self.i += 1;
            if c == close {
                break;
            }
            raw.push(c);
            if escapes && c == '\\' && self.i < self.cs.len() {
                raw.push(nx);
                self.i += 1;
            } else {
                dynamic |= close == '"' && matches!(c, '$' | '`');
            }
        }
        self.word.text.push_str(&match (close, escapes) {
            ('"', _) => unescape_dquoted(&raw),
            (_, true) => unescape_ansi(&raw),
            (_, false) => raw,
        });
        self.word.quoted = true;
        self.word.dynamic |= dynamic;
        self.in_word = true;
    }

    fn plain(&mut self) {
        let (c, nx) = (self.at(0), self.at(1));
        self.i += 1;
        match c {
            '\\' => {
                if nx != '\n' && nx != '\0' {
                    self.push(nx);
                }
                self.i += 1;
            }
            '\'' | '"' => self.quoted(c, c == '"'),
            // `$'…'` and `$"…"`
            '$' if matches!(nx, '\'' | '"') => {
                self.i += 1;
                self.quoted(nx, true);
            }
            ' ' | '\t' => self.end_word(),
            '#' if !self.in_word => self.i = self.line_end(),
            '\n' => {
                self.end_command(false);
                self.heredoc_bodies();
            }
            '&' if nx == '>' => {
                self.end_word();
                let op = if self.at(1) == '>' { "&>>" } else { "&>" };
                self.i += op.len() - 1;
                self.target_of = Some(op.to_owned());
            }
            ';' | '&' | '|' | '(' | ')' | '`' => {
                self.end_command(c == '|' && nx != '|');
                self.i += usize::from(matches!((c, nx), ('&', '&') | ('|', '|' | '&')));
            }
            '$' if nx == '(' => {
                self.end_command(false);
                self.i += 1;
            }
            '<' | '>' => self.redirect(c, nx),
            _ => {
                self.word.dynamic |= c == '$';
                self.push(c);
            }
        }
    }

    /// After `<` or `>`: a redirection operator, a process substitution `<(`, a here-string or a heredoc.
    fn redirect(&mut self, c: char, nx: char) {
        // a file descriptor just before the operator (`2>`) is part of it
        let mut op = if self.in_word && self.word.text.chars().all(|d| d.is_ascii_digit()) {
            self.in_word = false;
            std::mem::take(&mut self.word).text
        } else {
            self.end_word();
            String::new()
        };
        match (c, nx, self.at(1)) {
            ('<', '(', _) => {
                self.end_command(false);
                self.i += 1;
            }
            ('<', '<', '<') => {
                self.i += 2;
                self.target_of = Some("<<<".into());
            }
            ('<', '<', _) => self.heredoc(),
            _ => {
                op.push(c);
                if c == '>' && matches!(self.at(0), '>' | '|') {
                    op.push(self.at(0));
                    self.i += 1;
                }
                if self.at(0) == '&' {
                    op.push('&');
                    self.i += 1;
                }
                self.target_of = Some(op);
            }
        }
    }

    /// After `<<`: a heredoc's `[-]DELIM`; its body is read at the end of the line.
    fn heredoc(&mut self) {
        self.i += 1;
        let strip = self.at(0) == '-';
        self.i += usize::from(strip);
        while matches!(self.at(0), ' ' | '\t') {
            self.i += 1;
        }
        let word: String = self.cs[self.i..]
            .iter()
            .take_while(|c| !matches!(c, ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')'))
            .collect();
        self.i += word.chars().count();
        let delim = word.replace(['\'', '"', '\\'], "");
        if !delim.is_empty() {
            self.heredocs.push((delim, strip, self.out.len()));
        }
    }

    /// The bodies of the heredocs declared on the line just ended, each up to its delimiter line.
    fn heredoc_bodies(&mut self) {
        for (delim, strip, idx) in std::mem::take(&mut self.heredocs) {
            let mut body = String::new();
            while self.i < self.cs.len() {
                let end = self.line_end();
                let line: String = self.cs[self.i..end].iter().collect();
                self.i = (end + 1).min(self.cs.len());
                let line = if strip { line.trim_start_matches('\t') } else { &line };
                if line == delim {
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            if let Some(r) = self.out.get_mut(idx) {
                r.input = Some(body);
            }
        }
    }
}

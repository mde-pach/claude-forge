//! The one type-server skeleton both packs' `type-service` code runs on: a [`Protocol`] server, the files it was
//! shown, questions grouped by file and kind, diagnostics with and without the change, a declaration's name asked
//! of the server, and the cache of what dependencies declare. A [`Language`] adds what is its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use forge_core::file_uri::path_of;
use forge_sdk::types::{Ask, Decl, DiagFile, FileDiagnostics, Findings, Found, Known, Match, ServerError, TypeServer};

use crate::lsp::{Loc, Locations, Protocol, index_of, last_word, position, read_text, same_file};

/// One question's metavariable: (match index, metavariable, start, end).
pub(crate) type Item = (usize, String, usize, usize);

/// What a language adds to the skeleton.
pub(crate) trait Language: Send + Sized + 'static {
    /// Its server.
    type Server: Protocol + ?Sized;
    /// The separator of its module paths.
    const SEPARATOR: char;
    /// Whether its identifiers take `$`.
    const DOLLAR: bool;
    /// The directory its dependencies are installed in, as a path segment (`/site-packages/`).
    const DEPENDENCIES: &'static str;
    /// The declaration a definition at `loc` of the file `file` (its text `body`) names; `module`: the location is
    /// the file itself.
    fn decl(s: &TypeService<Self>, file: &Path, body: &str, loc: &Loc, module: bool) -> Decl;
    /// Whether byte `i` of `text` is inside an import statement.
    fn in_import(text: &str, i: usize) -> bool;
    /// Whether the name ending at byte `end` of `text` is called: the servers then add the declaration of the
    /// signature it is called with after its own.
    fn called(_text: &str, _end: usize) -> bool {
        false
    }
    /// What the `type` and `declared` questions of one file find.
    fn check(
        s: &mut TypeService<Self>,
        file: &Path,
        types: &[Item],
        declared: &[Item],
    ) -> Result<Findings, ServerError>;
    /// What the `deprecated` questions of one file find; none is asked by default (the questions fail).
    fn deprecated(_: &mut TypeService<Self>, _: &Path, items: &[Item]) -> Result<Findings, ServerError> {
        Ok(items
            .iter()
            .map(|(n, v, ..)| ((*n, v.clone()), Found::Decls { decls: vec![], known: Known::Unknown }))
            .collect())
    }
    /// Loads the project of `file`.
    fn warm(s: &mut TypeService<Self>, file: &Path) {
        let _ = s.sync(file);
    }
}

/// A language's server and what it was shown.
pub(crate) struct TypeService<L: Language> {
    /// The repository, canonical.
    pub(crate) root: PathBuf,
    /// The server.
    pub(crate) server: Box<L::Server>,
    /// What the language keeps.
    pub(crate) lang: L,
    texts: HashMap<PathBuf, String>,
    cache: HashMap<Loc, Vec<Decl>>,
    preload: Vec<PathBuf>,
}

impl<L: Language> TypeService<L> {
    /// The service of `server` in the repository at `root`; `preload`: the files to load once started.
    pub(crate) fn new(root: &Path, server: Box<L::Server>, lang: L, preload: Vec<PathBuf>) -> TypeService<L> {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        TypeService { root, server, lang, texts: HashMap::new(), cache: HashMap::new(), preload }
    }

    /// The file as it is on disk, shown when it differs from what the server has.
    pub(crate) fn sync(&mut self, file: &Path) -> Result<String, ServerError> {
        let text = read_text(file).ok_or_else(|| failed(format!("cannot read {}", file.display())))?;
        if self.texts.get(file) != Some(&text) {
            self.server.show(file, &text);
            self.texts.insert(file.to_path_buf(), text.clone());
        }
        Ok(text)
    }

    /// Shows `text` as `file` and remembers it as what the server has.
    pub(crate) fn show(&mut self, file: &Path, text: &str) {
        self.server.show(file, text);
        self.texts.insert(file.to_path_buf(), text.to_owned());
    }

    /// What a hierarchy from `loc` gave before, if it was kept.
    pub(crate) fn cached(&self, loc: &Loc) -> Option<Vec<Decl>> {
        self.cache.get(loc).cloned()
    }

    /// Keeps what a hierarchy from `loc` gave when it cannot change: declared outside the repository or among the
    /// dependencies.
    pub(crate) fn remember(&mut self, loc: &Loc, decls: &[Decl]) {
        let inside = std::fs::canonicalize(path_of(&loc.uri)).is_ok_and(|f| f.starts_with(&self.root));
        if !inside || loc.uri.contains(L::DEPENDENCIES) {
            self.cache.insert(loc.clone(), decls.to_vec());
        }
    }

    /// The declarations each expression's last name refers to, asked on the version the server has (`shown`: the
    /// text with `events` inserted).
    pub(crate) fn declared(
        &mut self,
        file: &Path,
        text: &str,
        named: &[Item],
        (shown, events): (&str, &[(usize, String)]),
    ) -> Result<Findings, ServerError> {
        let mut found = HashMap::new();
        let mut asked: Vec<(usize, bool, Locations)> = Vec::new();
        let mut at_of = Vec::new();
        for (n, v, s, e) in named {
            let expr = text.get(*s..*e).unwrap_or("");
            let name = last_word(expr, L::DOLLAR).filter(|(i, _)| *i == 0 || expr[..*i].trim_end().ends_with('.'));
            let Some((i, w)) = name else {
                found.insert((*n, v.clone()), Found::Decls { decls: vec![], known: Known::Unknown });
                continue;
            };
            let at = s + i;
            // where the name is in the version shown: past every insert at or before it
            let shift: usize = events.iter().filter(|(off, _)| *off <= at).map(|(_, p)| p.len()).sum();
            if !asked.iter().any(|a| a.0 == at) {
                let called = L::called(shown, at + shift + w.len());
                asked.push((at, called, self.server.locations("definition", file, position(shown, at + shift))));
            }
            at_of.push(((*n, v.clone()), at));
        }
        let mut answers: HashMap<usize, Found> = HashMap::new();
        for (at, called, later) in asked {
            let mut locs = later()?;
            if called && locs.len() > 1 {
                locs.pop();
            }
            let mut decls: Vec<Decl> = Vec::new();
            for (l, module) in locs {
                let f = path_of(&l.uri);
                let body = if same_file(&f, file) { Some(shown.to_owned()) } else { read_text(&f) };
                let Some(body) = body else { continue };
                if L::in_import(&body, index_of(&body, l.pos)) {
                    continue; // the server stopped at an import it could not resolve
                }
                push_new(&mut decls, L::decl(self, &f, &body, &l, module));
            }
            let known = if decls.is_empty() { Known::Unknown } else { Known::Known };
            answers.insert(at, Found::Decls { decls, known });
        }
        for (k, at) in at_of {
            if let Some(a) = answers.get(&at) {
                found.insert(k, a.clone());
            }
        }
        Ok(found)
    }
}

/// A failure of the server's.
pub(crate) fn failed(e: impl std::fmt::Display) -> ServerError {
    ServerError::Failed(e.to_string())
}

/// `d` added to `decls` unless it is there.
pub(crate) fn push_new(decls: &mut Vec<Decl>, d: Decl) {
    if !decls.contains(&d) {
        decls.push(d);
    }
}

/// The distinct ranges of `items` (clamped to `text`) and, for each item, the index of its range.
pub(crate) fn slots(text: &str, items: &[Item]) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let slot = items
        .iter()
        .map(|&(_, _, s, e)| {
            let r = (s.min(text.len()), e.min(text.len()));
            ranges.iter().position(|x| *x == r).unwrap_or_else(|| {
                ranges.push(r);
                ranges.len() - 1
            })
        })
        .collect();
    (ranges, slot)
}

/// A text with some of its ranges each wrapped in code that binds it to a fresh name.
pub(crate) struct Overlay {
    /// The text with the wrappings.
    pub(crate) text: String,
    /// The inserts: (offset in the text, piece).
    pub(crate) events: Vec<(usize, String)>,
    /// n → where range n's opening starts in the overlay.
    pub(crate) opens: Vec<Option<usize>>,
    /// n → where range n's closing starts in the overlay.
    pub(crate) closes: Vec<Option<usize>>,
}

/// `text` with each range `n` that is `active` wrapped in `wrap(n)`'s opening and closing. At one offset the
/// closings come first (inner first), then the openings (outer first).
pub(crate) fn overlay(
    text: &str,
    ranges: &[(usize, usize)],
    active: impl Fn(usize) -> bool,
    wrap: impl Fn(usize) -> (String, String),
) -> Overlay {
    let mut ev: Vec<(usize, u8, i64, usize, String)> = Vec::new();
    for (n, &(s, e)) in ranges.iter().enumerate().filter(|(n, _)| active(*n)) {
        let size = i64::try_from(e - s).unwrap_or(i64::MAX);
        let (open, close) = wrap(n);
        ev.push((s, 1, -size, n, open));
        ev.push((e, 0, size, n, close));
    }
    ev.sort();
    let mut out = String::with_capacity(text.len() + ev.len() * 24);
    let mut last = 0;
    let (mut opens, mut closes) = (vec![None; ranges.len()], vec![None; ranges.len()]);
    for (off, kind, _, n, piece) in &ev {
        out.push_str(&text[last..*off]);
        last = *off;
        if *kind == 1 {
            opens[*n] = Some(out.len());
        } else {
            closes[*n] = Some(out.len());
        }
        out.push_str(piece);
    }
    out.push_str(&text[last..]);
    Overlay { text: out, events: ev.into_iter().map(|(o, _, _, _, p)| (o, p)).collect(), opens, closes }
}

impl<L: Language> TypeServer for TypeService<L> {
    fn describe(&self) -> String {
        self.server.describe()
    }

    fn alive(&self) -> bool {
        self.server.alive()
    }

    fn stop(&mut self) {
        self.server.stop();
    }

    fn changed(&mut self, file: &Path) {
        if self.server.is_open(file) {
            if file.exists() {
                let _ = self.sync(file);
            }
            return;
        }
        self.server.changed_on_disk(file);
    }

    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError> {
        let mut by_file: Vec<(String, [Vec<Item>; 3])> = Vec::new();
        for (n, m) in matches.iter().enumerate() {
            for (var, question) in &m.questions {
                let Some(b) = m.bindings.get(var) else {
                    continue;
                };
                let i = by_file.iter().position(|f| f.0 == m.file).unwrap_or_else(|| {
                    by_file.push((m.file.clone(), Default::default()));
                    by_file.len() - 1
                });
                let k = match question.asks() {
                    Ask::Type => 0,
                    Ask::Declared => 1,
                    Ask::Deprecated => 2,
                };
                by_file[i].1[k].push((n, var.clone(), b.start, b.end));
            }
        }
        let mut found = HashMap::new();
        for (f, [types, declared, deprecated]) in by_file {
            let file = self.root.join(&f);
            if !types.is_empty() || !declared.is_empty() {
                found.extend(L::check(self, &file, &types, &declared)?);
            }
            if !deprecated.is_empty() {
                found.extend(L::deprecated(self, &file, &deprecated)?);
            }
        }
        Ok(found)
    }

    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        let mut out = Vec::new();
        for f in files {
            let path = self.root.join(&f.path);
            let Some(now) = read_text(&path) else {
                out.push(FileDiagnostics { path: f.path.clone(), now: vec![], base: vec![] });
                continue;
            };
            let base = match f.base.as_ref().and_then(|b| read_text(b)) {
                Some(b) => {
                    self.server.show(&path, &b);
                    self.server.diagnostics(&path, &f.path)?
                }
                None => vec![],
            };
            self.show(&path, &now);
            out.push(FileDiagnostics { path: f.path.clone(), now: self.server.diagnostics(&path, &f.path)?, base });
        }
        Ok(out)
    }

    fn module_separator(&self) -> char {
        L::SEPARATOR
    }

    fn preload(&self) -> Vec<PathBuf> {
        self.preload.clone()
    }

    fn warm(&mut self, file: &Path) {
        L::warm(self, file);
    }
}

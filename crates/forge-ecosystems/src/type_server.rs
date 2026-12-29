//! The one type-server skeleton both packs' `type-service` code runs on: a [`Protocol`] server, the files it was
//! shown, questions grouped by file and kind, diagnostics with and without the change, a declaration's name asked
//! of the server, and the cache of what dependencies declare. A [`Language`] adds what is its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use forge_core::file_uri::path_of;
use forge_sdk::lsp::Lsp;
use forge_sdk::position::Pos;
use forge_sdk::types::{
    Ask, Asked, Decl, DiagFile, FileChange, FileDiagnostics, Findings, Found, Known, Match, Question, RunningServer,
    ServedAsk, ServedFile, ServerError, TypeServer,
};
use serde_json::Value;

use crate::lsp::{Later, Loc, Locations, Protocol, last_word, same_file};
use forge_core::fs::read_lossy;
use forge_core::text::Dollar;

/// One question's metavariable: (match index, metavariable, start, end).
pub(crate) type Item = (usize, String, usize, usize);

/// What a language adds to the skeleton.
pub(crate) trait Language: Send + Sized + 'static {
    /// Its server.
    type Server: Protocol + ?Sized;
    /// The separator of its module paths.
    const SEPARATOR: char;
    /// Whether its identifiers take `$`.
    const DOLLAR: Dollar;
    /// The directories its dependencies are installed in, as path segments (`/site-packages/`).
    const DEPENDENCIES: &'static [&'static str];
    /// Whether a diagnostic of its LSP server is a syntax error.
    fn is_syntax(d: &Value) -> bool;
    /// The declaration a definition at `loc` of the file `file` (its text `body`) names; `module`: the location is
    /// the file itself.
    fn decl(s: &TypeService<Self>, file: &Path, body: &str, loc: &Loc, module: bool) -> Decl;
    /// Whether byte `i` of `text` is inside an import statement.
    fn in_import(text: &str, i: usize) -> bool;
    /// A `types` question begins: what it keeps of files may be stale.
    fn asking(&mut self) {}
    /// Whether `file` can see a type of one of `packages` (06.164); unsure is yes.
    fn reaches(&mut self, _file: &Path, _packages: &[String]) -> bool {
        true
    }
    /// Why the server cannot import any of `packages` where it type-checks (06.164); `None`: it can, or it cannot
    /// tell.
    fn unimportable(_s: &mut TypeService<Self>, _packages: &[String]) -> Result<Option<String>, ServerError> {
        Ok(None)
    }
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
    /// The declarations of the type declared at `loc` and of its supertypes.
    fn hierarchy(s: &mut TypeService<Self>, loc: &Loc) -> Result<Vec<Decl>, ServerError>;
    /// Whether a type's declaration says nothing of it (Python's `Any`): a type of only such declarations is unknown.
    fn says_nothing(_: &Decl) -> bool {
        false
    }
    /// What the `deprecated` questions of one file find; none is asked by default (the questions fail).
    fn deprecated(_: &mut TypeService<Self>, _: &Path, items: &[Item]) -> Result<Findings, ServerError> {
        Ok(items.iter().map(|(n, v, ..)| ((*n, v.clone()), decls_found(Vec::new(), |_| false))).collect())
    }
    /// Loads the project of `file`.
    fn warm(s: &mut TypeService<Self>, file: &Path) {
        let _ = s.sync(file);
    }
}

/// A language's server and what it keeps.
pub(crate) struct TypeService<L: Language> {
    /// The repository, canonical.
    pub(crate) root: PathBuf,
    /// The server.
    pub(crate) server: Box<L::Server>,
    /// What the language keeps.
    pub(crate) lang: L,
    cache: HashMap<Loc, Vec<Decl>>,
    preload: Vec<PathBuf>,
}

impl<L: Language> TypeService<L> {
    /// The service of `server` in the repository at `root`; `preload`: the files to load once started.
    pub(crate) fn new(root: &Path, server: Box<L::Server>, lang: L, preload: Vec<PathBuf>) -> TypeService<L> {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        TypeService { root, server, lang, cache: HashMap::new(), preload }
    }

    /// The file as it is on disk, shown when it differs from what the server has.
    pub(crate) fn sync(&mut self, file: &Path) -> Result<String, ServerError> {
        let text = read_lossy(file).ok_or_else(|| failed(format!("cannot read {}", file.display())))?;
        if !self.server.shows(file, &text) {
            self.server.show(file, &text);
        }
        Ok(text)
    }

    /// Where the syntax errors of what the server has for `file` start.
    pub(crate) fn syntax_errors(&self, file: &Path) -> Later<Vec<Pos>> {
        self.server.syntax_errors(file, L::is_syntax)
    }

    /// The declarations of the hierarchy from `loc`, kept when they cannot change: declared outside the repository or
    /// among the dependencies.
    fn hierarchy(&mut self, loc: &Loc) -> Result<Vec<Decl>, ServerError> {
        if let Some(c) = self.cache.get(loc) {
            return Ok(c.clone());
        }
        let decls = L::hierarchy(self, loc)?;
        let inside = std::fs::canonicalize(path_of(&loc.uri)).is_ok_and(|f| f.starts_with(&self.root));
        if !inside || L::DEPENDENCIES.iter().any(|d| loc.uri.contains(d)) {
            self.cache.insert(loc.clone(), decls.clone());
        }
        Ok(decls)
    }

    /// What `question` finds in `file` without the server: one only about packages the file cannot see holds nowhere in
    /// it, and one about packages the server cannot import has no answer (06.164). `None`: it is asked.
    fn unasked(&mut self, file: &str, question: &Question) -> Result<Option<Found>, ServerError> {
        let Some(packages) = packages_of(question) else { return Ok(None) };
        if let Some(why) = L::unimportable(self, &packages)? {
            return Ok(Some(Found::Unimportable(why)));
        }
        let reached = self.lang.reaches(&self.root.join(file), &packages);
        Ok((!reached).then(|| Found::Decls { decls: Vec::new(), known: Known::Known }))
    }

    /// What each of `wanted` finds of its range's type: `types[n]` the type definitions of range `n` (`None`: the
    /// range cannot be checked), each with its hierarchy; `slot`: each item's range.
    pub(crate) fn types_found(
        &mut self,
        wanted: &[Item],
        slot: &[usize],
        types: Vec<Option<Vec<Loc>>>,
    ) -> Result<Findings, ServerError> {
        let mut per_range = Vec::new();
        for locs in types {
            let Some(locs) = locs else {
                per_range.push(Found::Unchecked);
                continue;
            };
            let mut decls = Vec::new();
            for l in &locs {
                self.hierarchy(l)?.into_iter().for_each(|d| push_new(&mut decls, d));
            }
            per_range.push(decls_found(decls, L::says_nothing));
        }
        Ok(wanted.iter().zip(slot).map(|(w, &n)| ((w.0, w.1.clone()), per_range[n].clone())).collect())
    }

    /// The declarations `locs` name (an import the server stopped at names none), read in `shown` for `file`.
    fn named_by(&self, file: &Path, shown: &str, locs: Vec<(Loc, bool)>) -> Found {
        let mut decls: Vec<Decl> = Vec::new();
        for (l, module) in locs {
            let f = path_of(&l.uri);
            let body = if same_file(&f, file) { Some(shown.to_owned()) } else { read_lossy(&f) };
            // the server stopped at an import it could not resolve
            let Some(body) = body.filter(|b| !L::in_import(b, l.pos.index(b))) else { continue };
            push_new(&mut decls, L::decl(self, &f, &body, &l, module));
        }
        decls_found(decls, |_| false)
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
                found.insert((*n, v.clone()), decls_found(Vec::new(), |_| false));
                continue;
            };
            let at = s + i;
            // where the name is in the version shown: past every insert at or before it
            let shown_at = at + events.iter().filter(|(off, _)| *off <= at).map(|(_, p)| p.len()).sum::<usize>();
            if !asked.iter().any(|a| a.0 == at) {
                let called = L::called(shown, shown_at + w.len());
                asked.push((at, called, self.server.locations("definition", file, Pos::of(shown, shown_at))));
            }
            at_of.push(((*n, v.clone()), at));
        }
        let mut answers: HashMap<usize, Found> = HashMap::new();
        for (at, called, later) in asked {
            let mut locs = later()?;
            if called && locs.len() > 1 {
                locs.pop();
            }
            answers.insert(at, self.named_by(file, shown, locs));
        }
        found.extend(at_of.into_iter().filter_map(|(k, at)| Some((k, answers.get(&at)?.clone()))));
        Ok(found)
    }
}

/// What a question finds of `decls`: unknown when every one `says_nothing` (none: unknown).
fn decls_found(decls: Vec<Decl>, says_nothing: impl Fn(&Decl) -> bool) -> Found {
    let known = if decls.iter().all(says_nothing) { Known::Unknown } else { Known::Known };
    Found::Decls { decls, known }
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

/// What is asked of one file, by the kind of question.
#[derive(Default)]
struct FileItems {
    types: Vec<Item>,
    declared: Vec<Item>,
    deprecated: Vec<Item>,
}

impl FileItems {
    fn of(&mut self, ask: Ask) -> &mut Vec<Item> {
        match ask {
            Ask::Type => &mut self.types,
            Ask::Declared => &mut self.declared,
            Ask::Deprecated => &mut self.deprecated,
        }
    }
}

impl<L: Language> RunningServer for TypeService<L> {
    fn describe(&self) -> String {
        self.server.describe()
    }

    fn alive(&self) -> bool {
        self.server.alive()
    }

    fn stop(&mut self) {
        self.server.stop();
    }

    fn changed(&mut self, changes: &[FileChange]) {
        self.server.changed(changes);
    }

    fn relay(&mut self) -> Option<&mut Lsp> {
        self.server.relay()
    }
}

impl<L: Language> TypeServer for TypeService<L> {
    fn asking(&mut self) {
        self.lang.asking();
    }

    fn find(&mut self, matches: &[Match]) -> Result<Findings, ServerError> {
        let mut by_file: Vec<(&str, FileItems)> = Vec::new();
        let questions = matches.iter().enumerate().flat_map(|(n, m)| m.questions.iter().map(move |q| (n, m, q)));
        let mut found = HashMap::new();
        for (n, m, (var, question)) in questions {
            let Some(b) = m.bindings.get(var) else {
                continue;
            };
            if let Some(answer) = self.unasked(&m.file, question)? {
                found.insert((n, var.clone()), answer);
                continue;
            }
            let i = by_file.iter().position(|f| f.0 == m.file).unwrap_or_else(|| {
                by_file.push((&m.file, FileItems::default()));
                by_file.len() - 1
            });
            by_file[i].1.of(question.asks()).push((n, var.clone(), b.start, b.end));
        }
        for (f, items) in by_file {
            let file = self.root.join(f);
            if !items.types.is_empty() || !items.declared.is_empty() {
                found.extend(L::check(self, &file, &items.types, &items.declared)?);
            }
            if !items.deprecated.is_empty() {
                found.extend(L::deprecated(self, &file, &items.deprecated)?);
            }
        }
        Ok(found)
    }

    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, ServerError> {
        let mut out = Vec::new();
        for f in files {
            let path = self.root.join(&f.path);
            let Some(now) = read_lossy(&path) else {
                out.push(FileDiagnostics { path: f.path.clone(), now: vec![], base: vec![] });
                continue;
            };
            let base = f.base.as_ref().and_then(|b| read_lossy(b)).map(|b| {
                self.server.show(&path, &b);
                self.server.diagnostics(&path, &f.path)
            });
            // before any error is given: the server answers later questions from what it was shown last
            self.server.show(&path, &now);
            let base = base.transpose()?.unwrap_or_default();
            out.push(FileDiagnostics { path: f.path.clone(), now: self.server.diagnostics(&path, &f.path)?, base });
        }
        Ok(out)
    }

    fn served(&mut self, asked: &Asked, gone: &AtomicBool) -> Result<Vec<ServedFile>, ServerError> {
        let (files, overlay) = forge_sdk::lsp::absolute(&self.root, asked);
        match self.server.relay() {
            Some(lsp) => lsp.served_files(asked.ask.unwrap_or(ServedAsk::WorkspaceDiagnostic), &files, &overlay, gone),
            None => Err(failed(format!("{} answers no served operation", self.describe()))),
        }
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

/// The packages a `type` or `declared` question is only about: every spec names some; `None` otherwise.
fn packages_of(question: &Question) -> Option<Vec<String>> {
    let specs = match question {
        Question::Type(s) | Question::Declared(s) => s.as_slice(),
        Question::Deprecated(_) => return None,
    };
    let mut out = Vec::new();
    for s in specs {
        out.extend(s.package.as_ref()?.as_slice().iter().cloned());
    }
    (!out.is_empty()).then_some(out)
}

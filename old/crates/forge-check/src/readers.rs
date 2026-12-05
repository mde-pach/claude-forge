//! Findings read from a tool's output, as its adapter declares (§16.5, the adapter's
//! `findings.<op>`, [`forge_packs::reader::Reader`]): `forge_do <tool> <op>` on such an operation
//! picks the files, writes Forge's own files for the run, runs the tool once, per file or per
//! directory, and reads each output line (or JSON item) into a finding. A tool that reports on
//! the whole project (`attribute`) has its findings attributed to the change here (§10.4,
//! [`crate::builtins::whole`]): those in or about a touched file, and with `rerun` those a run
//! on the base copy did not have. Extensions that prepare a run themselves (`forge_tflint`) read
//! through [`read`] and get the fields.
//!
//! A tool that is missing or cannot run, and output that says it cannot judge here, are notes
//! for the person; only what the reader reads is a finding.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock};

use forge_core::builtin::BuiltinCtx;
use forge_core::{Finding, Note, NoteKind, Report};
use forge_packs::adapter::{Adapter, Adapters};
use forge_packs::reader::{
    Attribute, FileTest, Reader, ReaderArgs, ReaderEach, ReaderFiles, ReaderFormat, ReportFile,
    Written, placeholders,
};
use regex::Regex;

use crate::adapters::{DoCtx, picked, resolve_words, strip_ansi};
use crate::builtins::CheckCtx;
use crate::tools::ToolResolver;

/// Where a reader runs: the builtin's context, the checker's, the tools.
pub struct ReadEnv<'a> {
    pub ctx: &'a BuiltinCtx,
    pub check: &'a CheckCtx,
    pub tools: &'a dyn ToolResolver,
}

/// One call of a reading operation.
#[derive(Debug, Clone, Default)]
pub struct Call {
    /// The caller's arguments (`forge_do <tool> <op> <args>…`).
    pub args: Vec<String>,
    /// The copies' texts by path, in place of the files' (with `copies`): SQL a builtin rendered.
    pub texts: Vec<(String, String)>,
    /// Variables the tool runs with.
    pub env: Vec<(String, String)>,
    /// Where it runs from, in place of the repository (a builtin's base tree).
    pub cwd: Option<PathBuf>,
    /// The note when it could not run, in place of the reader's (`{why}`: the tool's last line).
    pub fails: Option<(NoteKind, String)>,
}

/// One finding read, with the fields it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: Option<String>,
    pub line: Option<u32>,
    pub message: String,
    pub fields: BTreeMap<String, String>,
    /// A list field's values (a cycle's members).
    pub lists: BTreeMap<String, Vec<String>>,
    /// Advice, not an error (the reader's `severity`).
    pub advice: bool,
}

/// What a reader read: findings, and notes for the person.
#[derive(Debug, Clone, Default)]
pub struct Read {
    pub hits: Vec<Hit>,
    pub notes: Vec<Note>,
    /// The hits are the change's own (the reader's `attribute`): the checker does not attribute
    /// them again.
    pub attributed: bool,
}

/// The reader of `op` of `tool` in this repository (after the adapter's pick), if it has one.
pub fn reader_of(
    root: &Path,
    tools: &dyn ToolResolver,
    tool: &str,
    op: &str,
) -> Option<(Arc<Adapter>, Reader)> {
    let name = picked(tool, root, tools);
    let a = Adapters::of(root).get(&name)?;
    let r = a.findings.get(op)?.clone();
    Some((a, r))
}

/// `forge_do <tool> <op> [args]` on an operation with a reader: the report the check prints;
/// None when the operation has none (it then runs as any operation does).
pub fn forge_do(tool: &str, op: &str, args: &[String], env: &ReadEnv<'_>) -> Option<Report> {
    let (_, reader) = reader_of(&env.ctx.root, env.tools, tool, op)?;
    let read = read(
        tool,
        op,
        &Call {
            args: args.to_vec(),
            ..Call::default()
        },
        env,
    );
    Some(report(env, &reader, read))
}

/// The findings of `read` as a report: the user's accepted changes dropped, each followed by
/// the reader's `hint`. Errors fail the check; without one, advice is given at Stop once per
/// turn; attributed findings are marked as the change's ([`crate::builtins::whole::settled`]).
pub fn report(env: &ReadEnv<'_>, reader: &Reader, read: Read) -> Report {
    let rule = &env.ctx.rule;
    let mut errors = Vec::new();
    let mut advice = Vec::new();
    for h in read.hits {
        let mut f = Finding::error(rule.clone(), &h.message);
        if let Some(p) = &h.path {
            f = f.at(p.as_str(), h.line);
        }
        if let Some(hint) = &reader.hint {
            let text = f.agent_text();
            if env
                .ctx
                .accepted
                .iter()
                .any(|a| *a == text || a.contains(&text))
            {
                continue;
            }
            f.message = format!("{}. {hint}", f.message.trim_end_matches('.'));
        }
        if h.advice {
            advice.push(f);
        } else {
            errors.push(f);
        }
    }
    if advice.is_empty() && !read.attributed {
        return Report {
            findings: errors,
            notes: read.notes,
        };
    }
    // a commit and the whole project's audit show a reader's advice to the person, without
    // failing (§10.7)
    let audit = env.check.mode == crate::builtins::RunMode::All
        && env.ctx.scope == forge_core::builtin::Scope::All;
    if audit || errors.is_empty() && env.check.mode == crate::builtins::RunMode::Changed {
        if audit && read.attributed && !errors.is_empty() {
            env.check.mark_attributed();
        }
        return Report {
            findings: errors
                .into_iter()
                .chain(advice.into_iter().map(|mut f| {
                    f.severity = forge_core::Severity::Advice;
                    f
                }))
                .collect(),
            notes: read.notes,
        };
    }
    let mut r =
        crate::builtins::whole::settled(env.ctx, env.check, errors, advice, read.attributed);
    r.notes.extend(read.notes);
    r
}

/// A note about the running rule.
fn note(env: &ReadEnv<'_>, kind: NoteKind, text: impl Into<String>) -> Note {
    crate::builtins::rule_note(env.ctx, kind, text)
}

/// Reads `op` of `tool` on `call`: an empty read when the operation has no reader.
pub fn read(tool: &str, op: &str, call: &Call, env: &ReadEnv<'_>) -> Read {
    let root = env.ctx.root.clone();
    let mut out = Read::default();
    let adapters = Adapters::of(&root);
    if let Some(e) = adapters.error() {
        out.notes
            .push(note(env, NoteKind::ForgeFailure, e.to_string()));
        return out;
    }
    let Some((adapter, reader)) = reader_of(&root, env.tools, tool, op) else {
        return out;
    };
    let words: Vec<&str> = adapter
        .ranges
        .iter()
        .filter_map(|r| r.ops.get(op).and_then(|w| w.as_deref()))
        .collect();
    // the caller's arguments the operation's `{1}`, `{2}`… take
    let ranks = words
        .iter()
        .flat_map(|w| placeholders(w))
        .filter_map(|p| p.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    let ranked: Vec<String> = call.args.iter().take(ranks).cloned().collect();
    let rest: Vec<String> = call.args.iter().skip(ranks).cloned().collect();
    let (codes, given) = match rest.iter().position(|a| a == "--") {
        Some(i) => (rest[..i].to_vec(), rest[i + 1..].to_vec()),
        None => match reader.args {
            ReaderArgs::Files => (Vec::new(), rest),
            ReaderArgs::Codes => (rest, Vec::new()),
        },
    };
    let given: Vec<String> = given.into_iter().filter(|f| !f.is_empty()).collect();
    let attribute = reader.attribute.as_ref();
    let uses_base = words.iter().any(|w| placeholders(w).contains("base"));
    // the whole project (`--all`, an audit): a reader with nothing to attribute to (`all: false`:
    // osv-scanner's advisories) still runs, its findings as advice; without a base otherwise
    // (a first commit) it does not
    let whole = env.ctx.scope == forge_core::builtin::Scope::All;
    let unattributed = attribute.is_some_and(|a| !a.all);
    if uses_base && all(env) || unattributed && all(env) && !whole {
        return out;
    }
    if !reader.requires.is_empty() && !reader.requires.iter().any(|t| holds(&root, t)) {
        return out;
    }
    let mut files = select(env, &reader, given, &call.texts);
    if files.is_empty() && all(env) && !reader.all.is_empty() {
        files = reader.all.clone();
    }
    if files.is_empty() && reader.files != ReaderFiles::None {
        return out;
    }
    let mut keep: BTreeSet<String> = codes.iter().cloned().collect();
    if let Some(k) = &reader.keep {
        match data_list(&root, k) {
            Ok(v) => keep.extend(v),
            Err(e) => {
                out.notes.push(note(env, NoteKind::ForgeFailure, e));
                return out;
            }
        }
    }
    let mut run = Run {
        env,
        tool,
        op,
        reader: &reader,
        ranked,
        codes,
        root: root.clone(),
        scratch: Scratch::new(env, &reader, tool, op),
        name: tool.to_string(),
        read: Read::default(),
        call,
        at: None,
        tree: None,
    };
    if let Err(n) = run.prepare(&files, &call.texts) {
        out.notes.push(n);
        return out;
    }
    if let Some(first) = &reader.first {
        match run.first(&first.op, &first.says, &call.env) {
            Ok(()) => {}
            Err(n) => {
                out.notes.push(n);
                return out;
            }
        }
    }
    let units: Vec<Unit> = match reader.each {
        ReaderEach::Run => vec![Unit {
            files: files.clone(),
            file: None,
            dir: None,
        }],
        ReaderEach::File => files
            .iter()
            .map(|f| Unit {
                files: vec![f.clone()],
                file: Some(f.clone()),
                dir: None,
            })
            .collect(),
        ReaderEach::Dir => files
            .iter()
            .map(|f| dir_of(f))
            .collect::<BTreeSet<String>>()
            .into_iter()
            .map(|d| Unit {
                files: Vec::new(),
                file: None,
                dir: Some(d),
            })
            .collect(),
    };
    for u in &units {
        if let Some(f) = &u.file
            && let Some(c) = reader.cannot.iter().find(|c| {
                let name = f.rsplit('/').next().unwrap_or(f);
                c.names
                    .iter()
                    .any(|g| crate::scope::glob_regex(g).is_match(name))
            })
        {
            let n = run.note(NoteKind::NotEnforced, c.says.replace("{file}", f));
            run.read.notes.push(n);
            continue;
        }
        let now = match run.once(u, &call.env) {
            Outcome::Hits(h) => h,
            Outcome::Skip(n) => {
                run.read.notes.push(n);
                continue;
            }
            Outcome::Stop(n) => {
                run.read.notes.push(n);
                break;
            }
        };
        let mut hits = match attribute {
            Some(a) if !all(env) => run.attribute(a, u, now),
            _ => now,
        };
        if unattributed && whole {
            for h in &mut hits {
                h.advice = true;
            }
        }
        run.read.hits.extend(hits);
    }
    let mut read = std::mem::take(&mut run.read);
    // what is kept: the codes asked, the check's own files, a finding once
    if !keep.is_empty() {
        read.hits
            .retain(|h| h.fields.get("code").is_none_or(|c| keep.contains(c)));
    }
    if reader.own_files {
        let own: BTreeSet<String> = change_files(env).into_iter().collect();
        read.hits
            .retain(|h| h.path.as_ref().is_some_and(|p| own.contains(p)));
    }
    let mut seen = BTreeSet::new();
    read.hits
        .retain(|h| seen.insert((h.path.clone(), h.line, h.message.clone())));
    let mut noted = BTreeSet::new();
    read.notes.retain(|n| noted.insert(n.text.clone()));
    out.hits = read.hits;
    out.notes.extend(read.notes);
    out.attributed = attribute.is_some();
    out
}

/// One run of the tool: the files it takes, or the file or directory it runs on.
struct Unit {
    files: Vec<String>,
    file: Option<String>,
    dir: Option<String>,
}

/// What a run gave: findings (possibly none), a note and the next run goes on, or a note that
/// holds for every run.
enum Outcome {
    Hits(Vec<Hit>),
    Skip(Note),
    Stop(Note),
}

/// A finding as attribution sees it ([`crate::builtins::whole::Located`]).
#[derive(Clone)]
struct Keyed {
    hit: Hit,
    key: String,
    about: Vec<String>,
}

impl crate::builtins::whole::Located for Keyed {
    fn path(&self) -> &str {
        self.hit.path.as_deref().unwrap_or("")
    }
    fn about(&self) -> Vec<&str> {
        self.about.iter().map(String::as_str).collect()
    }
    fn key(&self) -> String {
        self.key.clone()
    }
    fn line(&self) -> u32 {
        self.hit.line.unwrap_or(0)
    }
}

/// `--all`, or no base to compare with.
fn all(env: &ReadEnv<'_>) -> bool {
    env.ctx.scope == forge_core::builtin::Scope::All || env.ctx.base.is_none()
}

/// The check's files in a change; every in-scope file with `--all`.
fn change_files(env: &ReadEnv<'_>) -> Vec<String> {
    if all(env) {
        env.check.scope_files(&env.ctx.root)
    } else {
        env.check.files.clone()
    }
}

fn holds(root: &Path, t: &FileTest) -> bool {
    t.exists.iter().any(|f| root.join(f).is_file())
        || t.line.as_deref().is_some_and(|l| {
            let Ok(re) = Regex::new(l) else { return false };
            t.files.iter().any(|f| {
                std::fs::read_to_string(root.join(f))
                    .is_ok_and(|text| text.lines().any(|x| re.is_match(x)))
            })
        })
}

/// The files a run takes: the caller's, else the reader's default, those that exist, of the
/// role, named so, and that no format check formats.
fn select(
    env: &ReadEnv<'_>,
    reader: &Reader,
    given: Vec<String>,
    texts: &[(String, String)],
) -> Vec<String> {
    let root = &env.ctx.root;
    if reader.files == ReaderFiles::Top && texts.is_empty() && given.is_empty() {
        return top_level(root, &reader.names);
    }
    let mut files = if !texts.is_empty() {
        texts.iter().map(|(p, _)| p.clone()).collect()
    } else if !given.is_empty() {
        given
    } else {
        match reader.files {
            ReaderFiles::Given | ReaderFiles::None | ReaderFiles::Top => Vec::new(),
            ReaderFiles::Scope => env.check.scope_files(root),
            ReaderFiles::Change => change_files(env),
        }
    };
    let names: Vec<Regex> = reader
        .names
        .iter()
        .map(|g| crate::scope::glob_regex(g))
        .collect();
    files.retain(|f| {
        let name = f.rsplit('/').next().unwrap_or(f);
        (!texts.is_empty() || root.join(f).is_file())
            && reader
                .role
                .as_deref()
                .is_none_or(|r| env.check.roles.matches(r, f))
            && (names.is_empty() || names.iter().any(|n| n.is_match(name)))
    });
    let mut seen = BTreeSet::new();
    files.retain(|f| seen.insert(f.clone()));
    if reader.unformatted {
        files = unformatted(env, files);
    }
    files
}

/// The top-level directories and the root's files matching `names` that git sees (tracked, or
/// untracked and not ignored), hidden ones left out.
fn top_level(root: &Path, names: &[String]) -> Vec<String> {
    let names: Vec<Regex> = names.iter().map(|g| crate::scope::glob_regex(g)).collect();
    let mut out: Vec<String> = Vec::new();
    for f in repo_files(root, &[]) {
        let entry = match f.split_once('/') {
            Some((dir, _)) => dir.to_owned(),
            None if names.iter().any(|n| n.is_match(&f)) => f.clone(),
            None => continue,
        };
        if !entry.starts_with('.') && !out.contains(&entry) {
            out.push(entry);
        }
    }
    out.sort();
    out
}

/// The files no active format check covers (a formatter owns the others).
fn unformatted(env: &ReadEnv<'_>, files: Vec<String>) -> Vec<String> {
    use forge_packs::model::{Stage, Target};
    if env.check.checks.is_empty() || files.is_empty() {
        return files;
    }
    let cache = forge_home::Home::from_env().ok().map(|h| h.packs_dir());
    let Ok(set) = forge_packs::load(
        Some(&env.ctx.root),
        forge_packs::Options {
            cache_dir: cache.as_deref(),
        },
    ) else {
        return files;
    };
    let scopes: Vec<crate::scope::RuleScope> = set
        .packs
        .values()
        .flat_map(|p| p.rules.iter())
        .chain(set.local_rules.iter())
        .filter(|rule| env.check.checks.contains(&rule.id))
        .filter(|rule| {
            rule.enforce
                .iter()
                .any(|t| matches!(t, Target::Check(c) if c.stage == Stage::Format))
        })
        .map(|rule| crate::scope::RuleScope::of_check(rule, &env.check.roles, None))
        .collect();
    files
        .into_iter()
        .filter(|f| !scopes.iter().any(|s| s.matches(f)))
        .collect()
}

/// A builtin data entry (`<name>.<key>`).
fn data_value(root: &Path, at: &str) -> Result<serde_json::Value, String> {
    let (name, key) = at.split_once('.').unwrap_or((at, ""));
    let map = forge_packs::builtin_data::of(name, Some(root))?;
    map.get(key)
        .cloned()
        .ok_or_else(|| format!("builtin data {name} has no {key}"))
}

fn data_list(root: &Path, at: &str) -> Result<Vec<String>, String> {
    match data_value(root, at)? {
        serde_json::Value::Array(v) => Ok(v
            .into_iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()),
        _ => Err(format!("builtin data {at} is not a list")),
    }
}

use forge_core::text::{dir as dir_of, join};

/// Where a run keeps what Forge writes for it: the run's scratch directory for a shared reader
/// (so the next check of the run finds its output), else a temporary one.
enum Scratch {
    Shared(PathBuf),
    Temp(tempfile::TempDir),
    None,
}

impl Scratch {
    fn new(env: &ReadEnv<'_>, reader: &Reader, tool: &str, op: &str) -> Scratch {
        if reader.shared
            && let Some(t) = env.check.tmp.as_ref().filter(|t| t.is_dir())
        {
            let d = t.join(format!("forge-read-{tool}-{op}"));
            if std::fs::create_dir_all(&d).is_ok() {
                return Scratch::Shared(d);
            }
        }
        match tempfile::tempdir() {
            Ok(d) => Scratch::Temp(d),
            Err(_) => Scratch::None,
        }
    }

    fn path(&self) -> Option<&Path> {
        match self {
            Scratch::Shared(p) => Some(p),
            Scratch::Temp(d) => Some(d.path()),
            Scratch::None => None,
        }
    }
}

/// One reader's runs.
struct Run<'a> {
    env: &'a ReadEnv<'a>,
    tool: &'a str,
    op: &'a str,
    reader: &'a Reader,
    ranked: Vec<String>,
    codes: Vec<String>,
    root: PathBuf,
    scratch: Scratch,
    /// The tool that runs (its adapter's pick).
    name: String,
    read: Read,
    call: &'a Call,
    /// The tree the run is from, in place of the repository (the base copy, for `rerun`).
    at: Option<PathBuf>,
    /// The base tree (`base: {tree: true}`), made when a run first needs it.
    tree: Option<Result<crate::base_tree::BaseTree, String>>,
}

/// What a tool's run left.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Output {
    status: i32,
    stdout: String,
    stderr: String,
}

impl Output {
    fn both(&self) -> String {
        let sep = if self.stdout.is_empty() || self.stdout.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        strip_ansi(&format!("{}{sep}{}", self.stdout, self.stderr))
    }

    /// Why it could not run: its last line (on stderr, else on stdout).
    fn why(&self) -> String {
        let last = |s: &str| {
            strip_ansi(s)
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
        };
        last(&self.stderr)
            .or_else(|| last(&self.stdout))
            .unwrap_or_default()
    }
}

impl<'a> Run<'a> {
    fn note(&self, kind: NoteKind, text: impl Into<String>) -> Note {
        note(self.env, kind, text)
    }

    fn sub(&self, name: &str) -> Option<PathBuf> {
        self.scratch.path().map(|p| p.join(name))
    }

    /// Writes Forge's files for the run, the copies and the base.
    fn prepare(&mut self, files: &[String], texts: &[(String, String)]) -> Result<(), Note> {
        let fail = |what: &str, e: String| {
            note(
                self.env,
                NoteKind::ForgeFailure,
                format!("{} could not run ({what}: {e})", self.tool),
            )
        };
        if self.scratch.path().is_none() {
            return Err(fail("its scratch directory", "none".into()));
        }
        let empty = self.sub("scratch").expect("scratch");
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty)
            .map_err(|e| fail("its scratch directory", e.to_string()))?;
        for (name, w) in &self.reader.writes {
            let text = self.written(w).map_err(|e| fail(name, e))?;
            let p = self.sub(&w.file).expect("scratch");
            std::fs::write(&p, text).map_err(|e| fail(name, e.to_string()))?;
        }
        if let Some(c) = &self.reader.copies {
            let dir = self.sub("copies").expect("scratch");
            let _ = std::fs::remove_dir_all(&dir);
            for f in files {
                let to = dir.join(f);
                if let Some(p) = to.parent() {
                    std::fs::create_dir_all(p).map_err(|e| fail("its copies", e.to_string()))?;
                }
                let given = texts.iter().find(|(p, _)| p == f).map(|(_, t)| t.clone());
                let res = match given {
                    Some(t) => std::fs::write(&to, neutralise(&t, &c.neutralise)),
                    None if c.neutralise.is_empty() => {
                        std::fs::copy(self.root.join(f), &to).map(|_| ())
                    }
                    None => std::fs::read(self.root.join(f)).and_then(|b| {
                        std::fs::write(&to, neutralise(&String::from_utf8_lossy(&b), &c.neutralise))
                    }),
                };
                res.map_err(|e| fail("its copies", format!("{f}: {e}")))?;
            }
            std::fs::create_dir_all(&dir).map_err(|e| fail("its copies", e.to_string()))?;
        }
        if let ReportFile::Named(_) = &self.reader.report {
            let dir = self.sub("report").expect("scratch");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| fail("its report", e.to_string()))?;
        }
        if let Some(b) = self.reader.base.as_ref().filter(|b| !b.tree) {
            let dir = self.sub("base").expect("scratch");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| fail("its base", e.to_string()))?;
            let ctx = self.env.ctx;
            let copy = |from: &Path, to: &str| {
                let dest = dir.join(to);
                if let Some(p) = dest.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = std::fs::copy(from, dest);
            };
            let others = if b.files.is_empty() {
                Vec::new()
            } else {
                repo_files(&self.root, &b.files)
            };
            for f in others {
                if !ctx.changed.contains(&f) {
                    copy(&self.root.join(&f), &f);
                }
            }
            for f in &ctx.changed {
                if let Some(base) = &ctx.base {
                    let p = base.join(f);
                    if p.is_file() {
                        copy(&p, f);
                    }
                }
            }
        }
        Ok(())
    }

    /// A written file's text.
    fn written(&self, w: &Written) -> Result<String, String> {
        if let Some(t) = &w.text {
            let mut out = String::new();
            for l in t.split_inclusive('\n') {
                if l.contains("{code}") {
                    for c in &self.codes {
                        out.push_str(&l.replace("{code}", c));
                    }
                } else {
                    out.push_str(l);
                }
            }
            return Ok(out);
        }
        if let Some(d) = &w.data {
            return match data_value(&self.root, d)? {
                serde_json::Value::String(s) => Ok(s),
                _ => Err(format!("builtin data {d} is not a text")),
            };
        }
        let Some(b) = &w.blocks else {
            return Ok(String::new());
        };
        static TOP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^\s#]").expect("regex"));
        let mut out = String::new();
        let mut keep = false;
        for f in &b.files {
            for l in std::fs::read_to_string(self.root.join(f))
                .unwrap_or_default()
                .lines()
            {
                if TOP.is_match(l) {
                    keep = b.keep.iter().any(|k| {
                        l.strip_prefix(k.as_str())
                            .is_some_and(|rest| rest.trim_start().starts_with(':'))
                    });
                }
                if keep {
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
        Ok(out)
    }

    /// The operation's words for this run, placeholders filled.
    fn words(
        &self,
        words: &str,
        files: &[String],
        file: Option<&str>,
        dir: Option<&str>,
    ) -> Vec<String> {
        let path = |name: &str| -> Option<String> {
            let p = match name {
                "base" => match &self.tree {
                    Some(Ok(t)) => Some(t.path().to_path_buf()),
                    _ => self.sub("base"),
                },
                "cache" => Some(self.cache()),
                "report" => self.sub("report"),
                "scratch" => self.sub("scratch"),
                _ => {
                    let w = self.reader.writes.get(name)?;
                    self.sub(&w.file)
                }
            }?;
            Some(p.to_string_lossy().into_owned())
        };
        let mut out = Vec::new();
        for w in words.split(' ').filter(|w| !w.is_empty()) {
            if w == "{files}" {
                // a run on the base copy: the files it has
                out.extend(
                    files
                        .iter()
                        .filter(|f| self.at.as_ref().is_none_or(|a| a.join(f).exists()))
                        .cloned(),
                );
                continue;
            }
            let mut s = w.to_string();
            for p in placeholders(w) {
                let value = match p.as_str() {
                    "file" => file.map(str::to_string),
                    "dir" => dir.map(str::to_string),
                    "files" => None,
                    n if n.parse::<usize>().is_ok() => {
                        let i: usize = n.parse().unwrap_or(0);
                        Some(
                            self.ranked
                                .get(i.wrapping_sub(1))
                                .cloned()
                                .unwrap_or_default(),
                        )
                    }
                    n => path(n),
                };
                if let Some(v) = value {
                    s = s.replace(&format!("{{{p}}}"), &v);
                }
            }
            out.push(s);
        }
        out
    }

    /// Runs `op`; Err: a note (the tool is missing, cannot do the operation, rejected the
    /// command line, or could not start).
    fn exec(
        &mut self,
        op: &str,
        files: &[String],
        file: Option<&str>,
        dir: Option<&str>,
        env: &[(String, String)],
    ) -> Result<Output, Note> {
        let from = self.at.clone().unwrap_or_else(|| self.root.clone());
        let cwd = match (dir, self.reader.copies.is_some(), &self.call.cwd) {
            (Some(d), _, _) => from.join(d),
            (None, true, _) => self.sub("copies").expect("scratch"),
            (None, false, Some(c)) if self.at.is_none() => c.clone(),
            (None, false, _) => from,
        };
        let ctx = DoCtx {
            root: &self.root,
            cwd: &self.root,
            rule: &self.env.ctx.rule,
            tools: self.env.tools,
            stdin: None,
        };
        let (mut r, words) = resolve_words(self.tool, op, &ctx)?;
        self.name = r.name.clone();
        r.args = self.words(&words, files, file, dir);
        let argv = r.argv();
        // a shared run: the output another check of this run already had
        let cache = match &self.scratch {
            Scratch::Shared(d) if op == self.op => Some(d.join("output.json")),
            _ => None,
        };
        let key = format!("{}\n{}", cwd.display(), argv.join("\n"));
        if let Some(c) = &cache
            && let Ok(t) = std::fs::read_to_string(c)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
            && v["key"] == key.as_str()
            && let Ok(o) = serde_json::from_value::<Output>(v["output"].clone())
        {
            return Ok(o);
        }
        let mut c = Command::new(&argv[0]);
        c.args(&argv[1..])
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .env("NO_COLOR", "1");
        for (k, v) in env {
            c.env(k, v);
        }
        let o = c.output().map_err(|e| {
            self.note(
                NoteKind::MissingTool,
                format!("skipped: {} could not run: {e}", r.name),
            )
        })?;
        let status = o.status.code().unwrap_or(128 + 9);
        if let Some(why) = r.usage_error(op, status, &o.stdout, &o.stderr) {
            return Err(self.note(NoteKind::NotEnforced, why));
        }
        let out = Output {
            status,
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        };
        if let Some(c) = &cache {
            let v = serde_json::json!({"key": key, "output": out});
            let _ = std::fs::write(c, v.to_string());
        }
        Ok(out)
    }

    /// The reader's `first` operation, which must exit 0.
    fn first(&mut self, op: &str, says: &str, env: &[(String, String)]) -> Result<(), Note> {
        let o = self.exec(op, &[], None, None, env)?;
        if o.status == 0 {
            return Ok(());
        }
        let mut fields = BTreeMap::new();
        fields.insert("why".to_string(), o.why());
        Err(self.note(
            NoteKind::Environment,
            self.render(says, &fields, None, None),
        ))
    }

    /// A template with the fields, the tool, the run's file and directory and the caller's
    /// ranked arguments filled.
    fn render(
        &self,
        says: &str,
        fields: &BTreeMap<String, String>,
        file: Option<&str>,
        dir: Option<&str>,
    ) -> String {
        let mut s = says.to_string();
        for p in placeholders(says) {
            let v = match p.as_str() {
                "tool" => Some(self.name.clone()),
                "file" => file.map(str::to_string),
                "dir" => dir.map(str::to_string),
                n if n.parse::<usize>().is_ok() => {
                    let i: usize = n.parse().unwrap_or(0);
                    self.ranked.get(i.wrapping_sub(1)).cloned()
                }
                n => fields.get(n).cloned(),
            };
            s = s.replace(&format!("{{{p}}}"), &v.unwrap_or_default());
        }
        s
    }

    /// A directory of Forge's cache for the tool, kept between runs (`{cache}`); in the run's
    /// scratch directory when Forge has no home.
    fn cache(&self) -> PathBuf {
        let d = forge_home::Home::from_env()
            .map(|h| h.cache_root().join("infra").join(self.tool))
            .ok()
            .filter(|d| std::fs::create_dir_all(d).is_ok());
        d.unwrap_or_else(|| {
            let d = self.sub("cache").unwrap_or_else(std::env::temp_dir);
            let _ = std::fs::create_dir_all(&d);
            d
        })
    }

    /// The base copy's root: the scratch copy of its files, or the base tree (made once).
    fn base_root(&mut self) -> Result<PathBuf, String> {
        let Some(b) = &self.reader.base else {
            return Err("no base".into());
        };
        if !b.tree {
            return self
                .sub("base")
                .ok_or_else(|| "no scratch directory".into());
        }
        if self.tree.is_none() {
            let ctx = self.env.ctx;
            let inbase: Vec<String> = ctx
                .changed
                .iter()
                .filter(|p| ctx.base.as_ref().is_some_and(|b| b.join(p).is_file()))
                .cloned()
                .collect();
            let base = ctx.base.clone();
            self.tree = Some(crate::base_tree::build_at(
                &self.root,
                &|f| ctx.changed.iter().any(|c| c == f),
                &inbase,
                &|f| {
                    let p = base.as_ref()?.join(f);
                    p.is_file().then_some(p)
                },
                self.env.check.roles.patterns(crate::base_tree::TOOL_CACHES),
            ));
        }
        match self.tree.as_ref().expect("made") {
            Ok(t) => Ok(t.path().to_path_buf()),
            Err(e) => Err(e.clone()),
        }
    }

    /// The findings of a unit that are the change's (§10.4): in or about a touched file, and
    /// with `rerun` the others the same run on the base copy did not have.
    fn attribute(&mut self, a: &Attribute, u: &Unit, now: Vec<Hit>) -> Vec<Hit> {
        use crate::builtins::whole::{counted, touches};
        let ctx = self.env.ctx;
        let changed = |p: &str| ctx.changed.iter().any(|c| c == p);
        let touched = |p: &str| a.touched && changed(p);
        let keyed = |h: Hit| {
            let key = crate::jsonread::render(&a.key, &h.fields);
            let mut about: Vec<String> = Vec::new();
            for f in &a.about {
                match h.lists.get(f) {
                    Some(v) => about.extend(v.iter().cloned()),
                    None => about.extend(h.fields.get(f).filter(|v| !v.is_empty()).cloned()),
                }
            }
            Keyed { hit: h, key, about }
        };
        let now: Vec<Keyed> = now.into_iter().map(keyed).collect();
        let unkeyed = |v: Vec<Keyed>| v.into_iter().map(|k| k.hit).collect::<Vec<Hit>>();
        let only_touched = |now: Vec<Keyed>| -> Vec<Hit> {
            unkeyed(now.into_iter().filter(|k| touches(k, &touched)).collect())
        };
        if !a.rerun || (a.touched && now.iter().all(|k| touches(k, &touched))) {
            return only_touched(now);
        }
        let failed = |run: &Self, why: String| {
            let says = if a.touched {
                format!(
                    "its findings in other files could not be compared with the base: {why}; only those in the changed files count"
                )
            } else {
                format!("not checked: its findings could not be compared with the base: {why}")
            };
            run.note(NoteKind::Environment, says)
        };
        let base_root = match self.base_root() {
            Ok(p) => p,
            Err(why) => {
                let n = failed(self, why);
                self.read.notes.push(n);
                return only_touched(now);
            }
        };
        // a file or a directory the base did not have: nothing of it was there
        let had = match (&u.file, &u.dir) {
            (Some(f), _) => base_root.join(f).is_file(),
            (None, Some(d)) => base_root.join(d).is_dir(),
            _ => true,
        };
        let base: Vec<Keyed> = if had {
            self.at = Some(base_root);
            let call = self.call;
            let got = self.once(u, &call.env);
            self.at = None;
            match got {
                Outcome::Hits(h) => h.into_iter().map(keyed).collect(),
                Outcome::Skip(n) | Outcome::Stop(n) => {
                    let n = failed(self, n.text);
                    self.read.notes.push(n);
                    return only_touched(now);
                }
            }
        } else {
            Vec::new()
        };
        let root = self.root.clone();
        let gone = |p: &str| !root.join(p).exists();
        let mut hits = unkeyed(counted(&now, &base, &touched, &gone));
        // nothing to compare with: what the reader says such findings are
        if !had && a.no_base == Some(forge_packs::reader::NoBase::Advice) {
            for h in &mut hits {
                h.advice = true;
            }
        }
        hits
    }

    /// One run of the unit, from the repository or (`at`) the base copy.
    fn once(&mut self, u: &Unit, env: &[(String, String)]) -> Outcome {
        let file = u.file.as_deref();
        let dir = u.dir.as_deref();
        if let (Some(f), Some(_)) = (file, &self.reader.base)
            && self.at.is_none()
            && !self.reader.attribute.as_ref().is_some_and(|a| a.rerun)
            && !self.sub("base").is_some_and(|b| b.join(f).is_file())
        {
            return Outcome::Hits(Vec::new());
        }
        let o = match self.exec(self.op, &u.files, file, dir, env) {
            Ok(o) => o,
            Err(n) => return Outcome::Stop(n),
        };
        let both = o.both();
        let ok = self.reader.exit.ok.contains(&o.status);
        let found = self.reader.exit.found.contains(&o.status);
        if !ok {
            for s in &self.reader.skips {
                if Regex::new(&s.pattern).is_ok_and(|re| re.is_match(&both)) {
                    return Outcome::Skip(self.note(
                        NoteKind::Environment,
                        self.render(&s.says, &BTreeMap::new(), file, dir),
                    ));
                }
            }
        }
        let could_not = |run: &Self| {
            let mut fields = BTreeMap::new();
            fields.insert("why".to_string(), o.why());
            fields.insert("status".to_string(), o.status.to_string());
            let (kind, says) = run.call.fails.clone().unwrap_or_else(|| {
                (
                    match run.reader.fails_on {
                        forge_packs::reader::FailsOn::Forge => NoteKind::ForgeFailure,
                        forge_packs::reader::FailsOn::Environment => NoteKind::Environment,
                    },
                    run.reader
                        .fails
                        .clone()
                        .unwrap_or_else(|| "{tool} could not run ({why})".into()),
                )
            });
            run.note(kind, run.render(&says, &fields, file, dir))
        };
        if !ok && !found {
            return Outcome::Skip(could_not(self));
        }
        let text = match &self.reader.report {
            ReportFile::Is(false) => both.clone(),
            r => {
                let mut p = self.sub("report").expect("scratch");
                if let ReportFile::Named(n) = r {
                    p = p.join(n);
                }
                strip_ansi(&std::fs::read_to_string(&p).unwrap_or_default())
            }
        };
        let hits = if self.reader.format == ReaderFormat::Json {
            match self.json_hits(&text, &both, o.status, file, dir) {
                Ok(h) => h,
                Err(why) => {
                    return Outcome::Skip(self.note(
                        NoteKind::ForgeFailure,
                        format!(
                            "not checked: {}'s report could not be read: {why}",
                            self.name
                        ),
                    ));
                }
            }
        } else {
            self.lines(&text, &both, o.status, file, dir)
        };
        if found && hits.is_empty() {
            return Outcome::Skip(could_not(self));
        }
        Outcome::Hits(hits)
    }

    /// The findings of a JSON report: each item of `json.items` read into fields, then `read`'s
    /// patterns.
    fn json_hits(
        &self,
        text: &str,
        output: &str,
        status: i32,
        file: Option<&str>,
        dir: Option<&str>,
    ) -> Result<Vec<Hit>, String> {
        let Some(spec) = &self.reader.json else {
            return Ok(Vec::new());
        };
        let doc = crate::jsonread::document(text, &spec.items)?;
        let from = self.at.clone().unwrap_or_else(|| self.root.clone());
        let line_of = |p: &str, needle: &str| line_quoting(&from.join(p), needle);
        let patterns = self.patterns();
        let mut hits = Vec::new();
        let prefixes = self.prefixes();
        // a path as the repository's: relative to it, and to a run's directory when the tool
        // printed it relative to that
        let clean = |raw: &str| {
            let in_repo = prefixes
                .iter()
                .any(|(pre, repo)| *repo && raw.starts_with(pre.as_str()));
            let mut v = raw.to_string();
            for (p, _) in &prefixes {
                v = v.replace(p.as_str(), "");
            }
            let mut v = v.trim().to_string();
            if in_repo {
                while let Some(r) = v.strip_prefix("./") {
                    v = r.to_string();
                }
            }
            v
        };
        for item in crate::jsonread::items(&doc, spec, &clean, &line_of) {
            let mut fields = item.fields;
            let lists = item.lists;
            if let Some(path) = fields.get("path").cloned() {
                fields.insert("path".into(), self.repo_path(&path, dir));
            }
            fields.insert("status".into(), status.to_string());
            self.swap(&mut fields);
            let Some((fields, p)) = crate::jsonread::matched(&patterns, fields) else {
                continue;
            };
            if let Some(mut h) = self.hit(fields, p, output, file, dir) {
                if h.line == Some(0) {
                    h.line = None;
                }
                h.lists = lists;
                hits.push(h);
            }
        }
        Ok(hits)
    }

    /// The reader's patterns, compiled.
    fn patterns(&self) -> Vec<(Regex, &'a forge_packs::reader::LinePattern)> {
        self.reader
            .read
            .iter()
            .filter_map(|p| Regex::new(&p.pattern).ok().map(|r| (r, p)))
            .collect()
    }

    /// A value without the prefixes of the repository's and Forge's directories.
    fn clean(&self, v: &str) -> String {
        let mut v = v.to_string();
        for (p, _) in &self.prefixes() {
            v = v.replace(p.as_str(), "");
        }
        v.trim().to_string()
    }

    /// A path the tool printed as the repository's: relative to it, and to a run's directory
    /// when it printed it relative to that.
    fn repo_path(&self, raw: &str, dir: Option<&str>) -> String {
        let in_repo = self
            .prefixes()
            .iter()
            .any(|(pre, repo)| *repo && raw.starts_with(pre.as_str()));
        let mut q = self.clean(raw);
        while let Some(r) = q.strip_prefix("./") {
            q = r.to_string();
        }
        if !in_repo && let Some(d) = dir {
            q = join(d, &q);
        }
        q
    }

    /// A finding about two places read from the other side, when its own file is not touched
    /// and the other is (the reader's `attribute.swap`).
    fn swap(&self, fields: &mut BTreeMap<String, String>) {
        let Some(a) = &self.reader.attribute else {
            return;
        };
        let Some(other) = a.swap.get("path") else {
            return;
        };
        let changed = |k: &str| {
            fields
                .get(k)
                .is_some_and(|p| self.env.ctx.changed.iter().any(|c| c == p))
        };
        if changed("path") || !changed(other) {
            return;
        }
        for (x, y) in &a.swap {
            let vx = fields.remove(x);
            let vy = fields.remove(y);
            if let Some(v) = vy {
                fields.insert(x.clone(), v);
            }
            if let Some(v) = vx {
                fields.insert(y.clone(), v);
            }
        }
    }

    /// The prefixes a tool prints before repository paths: the repository's and Forge's own
    /// directories.
    fn prefixes(&self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let mut add = |p: PathBuf, repo: bool| {
            for q in [p.clone(), std::fs::canonicalize(&p).unwrap_or(p)] {
                let s = format!("{}/", q.display());
                if s.len() > 1 && !out.iter().any(|(x, _)| *x == s) {
                    out.push((s, repo));
                }
            }
        };
        if let Some(s) = self.scratch.path() {
            for d in ["copies", "base"] {
                add(s.join(d), true);
            }
            add(s.to_path_buf(), false);
        }
        add(self.root.clone(), true);
        if let Some(a) = &self.at {
            add(a.clone(), true);
        }
        // the longest first: a directory inside another
        out.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        out
    }

    /// The findings of one run's output.
    fn lines(
        &self,
        text: &str,
        output: &str,
        status: i32,
        file: Option<&str>,
        dir: Option<&str>,
    ) -> Vec<Hit> {
        let patterns = self.patterns();
        let clean = |v: &str| self.clean(v);
        let mut hits = Vec::new();
        let mut pending: Option<(BTreeMap<String, String>, &forge_packs::reader::LinePattern)> =
            None;
        let emit = |hits: &mut Vec<Hit>,
                    fields: BTreeMap<String, String>,
                    p: &forge_packs::reader::LinePattern| {
            if let Some(h) = self.hit(fields, p, output, file, dir) {
                hits.push(h);
            }
        };
        for raw in text.lines() {
            let mut fields: BTreeMap<String, String> = BTreeMap::new();
            let subject = match self.reader.format {
                ReaderFormat::Lines | ReaderFormat::Json => raw.to_string(),
                ReaderFormat::Annotations => {
                    let Some(a) = annotation(raw) else { continue };
                    fields = a;
                    fields.get("message").cloned().unwrap_or_default()
                }
            };
            let Some((re, p)) = patterns.iter().find(|(re, _)| re.is_match(&subject)) else {
                if self.reader.unmatched && !raw.trim().is_empty() {
                    hits.push(Hit {
                        path: None,
                        line: None,
                        message: clean(raw),
                        fields: BTreeMap::new(),
                        lists: BTreeMap::new(),
                        advice: false,
                    });
                }
                continue;
            };
            if let Some(c) = re.captures(&subject) {
                for name in re.capture_names().flatten() {
                    if let Some(m) = c.name(name) {
                        fields.insert(name.to_string(), m.as_str().to_string());
                    }
                }
            }
            let mut both = fields.clone();
            for (k, t) in &p.sets {
                both.insert(k.clone(), crate::jsonread::render(t, &fields));
            }
            fields = both;
            // the raw path tells whether it was the repository's or relative to the run
            if let Some(path) = fields.get("path").cloned() {
                fields.insert("path".into(), self.repo_path(&path, dir));
            }
            for (k, v) in fields.iter_mut() {
                if k != "path" {
                    *v = clean(v);
                }
            }
            fields.insert("status".into(), status.to_string());
            self.swap(&mut fields);
            if p.end {
                if let Some((f, pp)) = pending.take() {
                    emit(&mut hits, f, pp);
                }
                continue;
            }
            if p.start {
                if let Some((f, pp)) = pending.take() {
                    emit(&mut hits, f, pp);
                }
                pending = Some((fields, p));
                continue;
            }
            if p.adds {
                if let Some((pf, _)) = pending.as_mut() {
                    for (k, v) in fields {
                        pf.entry(k).or_insert(v);
                    }
                }
                continue;
            }
            emit(&mut hits, fields, p);
        }
        if let Some((f, pp)) = pending.take() {
            emit(&mut hits, f, pp);
        }
        hits
    }

    /// The finding of one line (or block): its level kept, its location, its text.
    fn hit(
        &self,
        mut fields: BTreeMap<String, String>,
        p: &forge_packs::reader::LinePattern,
        output: &str,
        file: Option<&str>,
        dir: Option<&str>,
    ) -> Option<Hit> {
        let advice = match &self.reader.severity {
            Some(sev) => !sev.of(fields.get(&sev.field).map(String::as_str))?,
            None => false,
        };
        if self.reader.zero_based {
            for k in ["line", "column"] {
                if let Some(n) = fields.get(k).and_then(|v| v.parse::<u32>().ok()) {
                    fields.insert(k.into(), (n + 1).to_string());
                }
            }
        }
        let mut path = fields.get("path").filter(|p| !p.is_empty()).cloned();
        if path.is_none() && self.reader.on_file {
            path = file.map(str::to_string);
        }
        let line = path.as_ref().map(|_| {
            fields
                .get("line")
                .and_then(|l| l.parse::<u32>().ok())
                .unwrap_or(0)
        });
        let says = p.says.as_deref().unwrap_or("{message}");
        let mut message = self.render(says, &fields, file, dir);
        if path.is_none()
            && let Some(d) = dir
        {
            message = format!("{d}: {message}");
        }
        if p.output {
            for l in output.lines().filter(|l| !l.trim().is_empty()) {
                message.push_str("\n  ");
                message.push_str(l);
            }
        }
        if p.once
            && let Scratch::Shared(d) = &self.scratch
        {
            let mark = d.join(format!(
                "once-{}",
                hash_hex(&format!("{path:?}{line:?}{message}"))
            ));
            if mark.exists() {
                return None;
            }
            let _ = std::fs::write(&mark, b"");
        }
        Some(Hit {
            path,
            line,
            message,
            fields,
            lists: BTreeMap::new(),
            advice,
        })
    }
}

/// The 1-based line of the file at `path` that first holds `needle` in quotes (an import of
/// that specifier).
fn line_quoting(path: &Path, needle: &str) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    let quoted = [
        format!("\"{needle}\""),
        format!("'{needle}'"),
        format!("`{needle}`"),
    ];
    text.lines()
        .position(|l| quoted.iter().any(|q| l.contains(q.as_str())))
        .map(|i| i as u32 + 1)
}

fn hash_hex(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Each text of `with` replaced by its replacement.
fn neutralise(text: &str, with: &indexmap::IndexMap<String, String>) -> String {
    let mut t = text.to_string();
    for (from, to) in with {
        t = t.replace(from.as_str(), to);
    }
    t
}

/// The repository's files (tracked, and untracked but not ignored) matching git pathspecs.
fn repo_files(root: &Path, specs: &[String]) -> Vec<String> {
    let mut args = vec![
        "ls-files".to_string(),
        "-z".into(),
        "--cached".into(),
        "--others".into(),
        "--exclude-standard".into(),
        "--".into(),
    ];
    args.extend(specs.iter().cloned());
    let out = Command::new(crate::change::git_exe())
        .args(&args)
        .current_dir(root)
        .stderr(Stdio::null())
        .output();
    let mut v: Vec<String> = match out {
        Ok(o) if o.status.success() => crate::change::split_z(&o.stdout).collect(),
        _ => Vec::new(),
    };
    v.sort();
    v.dedup();
    v
}

/// The fields of a GitHub annotation line (`::error file=…,line=…,title=…::message`): `level`,
/// each `key=value`, `message`, and `path`, `column` and `code` for `file`, `col` and `title`.
pub fn annotation(l: &str) -> Option<BTreeMap<String, String>> {
    let rest = l.strip_prefix("::")?;
    let (level, rest) = rest.split_once(' ')?;
    if !matches!(level, "error" | "warning" | "notice") {
        return None;
    }
    let (meta, msg) = rest.split_once("::").unwrap_or((rest, ""));
    let mut f = BTreeMap::new();
    f.insert("level".to_string(), level.to_string());
    for kv in meta.split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            f.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    for (from, to) in [("file", "path"), ("col", "column"), ("title", "code")] {
        if let Some(v) = f.get(from).cloned() {
            f.entry(to.to_string()).or_insert(v);
        }
    }
    f.insert("message".to_string(), msg.to_string());
    Some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotations() {
        let f = annotation("::error file=a.yml,line=3,title=unpinned-uses::a.yml:3: x: y").unwrap();
        assert_eq!(f["level"], "error");
        assert_eq!(f["path"], "a.yml");
        assert_eq!(f["line"], "3");
        assert_eq!(f["code"], "unpinned-uses");
        assert_eq!(f["message"], "a.yml:3: x: y");
        assert!(annotation("::group::a.sql").is_none());
    }
}

//! Reading a tool's output: which diagnostics name the change (`forge_diagnostics`), their
//! keys for comparing a typecheck with the base (`forge_diag_keys`), the excerpt of a failed run
//! (`forge_excerpt`), and the paths a workspace package's run prints (`forge_prefix_paths`).
//!
//! The engine knows one form of location, `path:line[:column]` (after an optional `--> `); the
//! other forms a line names a file in, and the lines an excerpt shows first, are the adapters'
//! `diagnostics` (§16.5, [`forge_packs::diagnostics`]): [`Formats`], every adapter's, since a
//! check's command may run any tool.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use forge_core::Finding;
use regex::Regex;

use crate::adapters::strip_ansi;
use crate::change::ChangeSet;

macro_rules! re {
    ($name:ident, $src:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($src).expect("regex"));
    };
}

re!(WARN_WORD, r"(^|[^A-Za-z])[Ww]arning([^A-Za-z]|$)");
re!(ZERO, r"(^|[^0-9])0 (errors?|warnings?)([^A-Za-z]|$)");
re!(LEAD, r"^\s*(-->\s*)?");
re!(
    COLON,
    r"^(?P<path>[^\s:(]+):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?"
);

/// A failure's line form, compiled.
struct Failure {
    pattern: Regex,
    section: bool,
    most: Option<usize>,
    block: Option<Block>,
}

struct Block {
    until: Regex,
    skip: Option<Regex>,
    lines: usize,
    keep: Option<Regex>,
    frame: Option<Regex>,
    frame_not: Option<Regex>,
}

/// The adapters' `diagnostics`, compiled: the forms of the lines that name a file, and those an
/// excerpt shows first.
#[derive(Default)]
pub struct Formats {
    /// A file's header, and its diagnostics' lines below it.
    headers: Vec<(Regex, Regex)>,
    /// Other forms of location than `path:line[:column]`.
    locations: Vec<Regex>,
    /// Lines naming a file without a location; whether the line is an error, and what it means
    /// when it says nothing else.
    files: Vec<(Regex, bool, Option<String>)>,
    /// Diagnostics whose message is below their line: the noise ending the line, the message's,
    /// a notice's (the block dropped).
    messages: Vec<(Regex, Regex, Option<Regex>)>,
    /// Lines naming a failing test's file.
    tests: Vec<Regex>,
    /// The run summaries.
    summary: Vec<Regex>,
    /// The lines about the whole run (the adapters' `totals`), dropped from findings.
    totals: Vec<Regex>,
    /// Each tool's failure forms.
    failures: Vec<Vec<Failure>>,
    /// Each tool's fix summary: its start, file and code lines.
    fixes: Vec<[Regex; 3]>,
}

impl Formats {
    /// The formats of `diagnostics` (each tool's, in order).
    pub fn new(diagnostics: &[(String, forge_packs::diagnostics::Diagnostics)]) -> Formats {
        let re = |p: &str| Regex::new(p).ok();
        let mut f = Formats::default();
        // Forge's own: a check that ran out of time
        f.summary.extend(re(r"^forge: timed out"));
        for (_, d) in diagnostics {
            for l in &d.lines {
                let Some(p) = re(&l.pattern) else { continue };
                match &l.header {
                    Some(h) => f.headers.extend(re(h).map(|h| (h, p))),
                    None if l.test => f.tests.push(p),
                    None if l.location => f.locations.push(p),
                    None => f.files.push((p, l.error, l.message.clone())),
                }
            }
            f.totals.extend(d.totals.iter().filter_map(|t| re(t)));
            for m in &d.messages {
                if let (Some(h), Some(t)) = (re(&m.heading), re(&m.text)) {
                    f.messages.push((h, t, m.info.as_deref().and_then(re)));
                }
            }
            if let Some(x) = &d.fixes
                && let (Some(s), Some(file), Some(code)) = (re(&x.start), re(&x.file), re(&x.code))
            {
                f.fixes.push([s, file, code]);
            }
            let Some(e) = &d.excerpt else { continue };
            f.summary.extend(e.summary.iter().filter_map(|s| re(s)));
            let forms: Vec<Failure> = e
                .failures
                .iter()
                .filter_map(|x| {
                    let block = match &x.block {
                        Some(b) => Some(Block {
                            until: re(&b.until)?,
                            skip: b.skip.as_deref().and_then(re),
                            lines: b.lines,
                            keep: b.keep.as_deref().and_then(re),
                            frame: b.frame.as_deref().and_then(re),
                            frame_not: b.frame_not.as_deref().and_then(re),
                        }),
                        None => None,
                    };
                    Some(Failure {
                        pattern: re(&x.pattern)?,
                        section: x.section,
                        most: x.most,
                        block,
                    })
                })
                .collect();
            if !forms.is_empty() {
                f.failures.push(forms);
            }
        }
        f
    }

    /// The formats of the repository at `root`'s adapters (read once per process).
    pub fn of(root: &Path) -> Arc<Formats> {
        static BY_ROOT: LazyLock<Mutex<HashMap<PathBuf, Arc<Formats>>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));
        if let Some(f) = BY_ROOT.lock().ok().and_then(|m| m.get(root).cloned()) {
            return f;
        }
        let adapters = crate::adapters::Adapters::of(root);
        let f = Arc::new(Formats::new(&forge_packs::diagnostics::of(&adapters)));
        if let Ok(mut m) = BY_ROOT.lock() {
            m.insert(root.to_path_buf(), f.clone());
        }
        f
    }

    /// The built-in adapters' formats.
    pub fn builtin() -> Arc<Formats> {
        static BUILTIN: LazyLock<Arc<Formats>> = LazyLock::new(|| {
            Arc::new(Formats::new(&forge_packs::diagnostics::of(
                &crate::adapters::Adapters::builtin(),
            )))
        });
        BUILTIN.clone()
    }

    /// The location `l` (without its lead) starts with: its path, its line, and where it ends.
    fn location<'a>(&self, l: &'a str) -> Option<(&'a str, &'a str, usize)> {
        std::iter::once(&*COLON)
            .chain(&self.locations)
            .find_map(|re| {
                let c = re.captures(l)?;
                let path = c.name("path")?.as_str();
                let line = c.name("line").map_or("", |m| m.as_str());
                Some((path, line, c.get(0)?.end()))
            })
    }

    /// What a fix run's output says it fixed, by the tools' fix summaries: (file, code) pairs.
    pub fn fixed(&self, out: &str) -> Vec<(String, String)> {
        let mut res = Vec::new();
        for [start, file, code] in &self.fixes {
            let mut on = false;
            let mut path = String::new();
            for l in out.lines() {
                if start.is_match(l) {
                    on = true;
                    continue;
                }
                if on && let Some(p) = file.captures(l).and_then(|c| c.name("path")) {
                    path = p.as_str().to_string();
                    continue;
                }
                if on && let Some(c) = code.captures(l).and_then(|c| c.name("code")) {
                    res.push((path.clone(), c.as_str().to_string()));
                }
                if l.is_empty() {
                    on = false;
                }
            }
        }
        res
    }

    /// The file a line names without a location, and whether the line is an error.
    fn file<'a>(&self, l: &'a str) -> Option<(&'a str, bool)> {
        self.files
            .iter()
            .find_map(|(re, error, _)| Some((re.captures(l)?.name("path")?.as_str(), *error)))
    }

    /// The file a line names without a location, and what it says about it: the rest of the
    /// line, else the form's `message`, else the line.
    fn file_finding(&self, l: &str) -> Option<(String, String)> {
        self.files.iter().find_map(|(re, _, message)| {
            let c = re.captures(l)?;
            let path = c.name("path")?.as_str().to_string();
            let rest = l[c.get(0)?.end()..]
                .trim()
                .trim_start_matches(':')
                .trim_start();
            let text = if !rest.is_empty() {
                rest.to_string()
            } else {
                message.clone().unwrap_or_else(|| l.to_string())
            };
            Some((path, text))
        })
    }

    /// Whether a line names a file: a location, or a file a form names.
    /// `out` without the lines about the whole run (the adapters' `totals`); `out` itself when
    /// nothing else is left.
    pub fn without_totals(&self, out: &str) -> String {
        if self.totals.is_empty() {
            return out.to_string();
        }
        let kept: Vec<&str> = out
            .lines()
            .filter(|l| {
                let l = strip_ansi(l);
                !self.totals.iter().any(|t| t.is_match(l.trim_start()))
            })
            .collect();
        if kept.iter().all(|l| l.trim().is_empty()) {
            return out.to_string();
        }
        // no blank lines left where the dropped ones ended it
        kept.join("\n").trim_end().to_string()
    }

    pub fn names_a_file(&self, line: &str) -> bool {
        let line = strip_ansi(line);
        let l = LEAD.replace(&line, "");
        self.location(&l).is_some() || self.file(&l).is_some()
    }

    /// A run's output with each diagnostic whose message is below its line (§16.5 `messages`)
    /// read as one line, `<its line, less the noise>: <message>`; the lines below it dropped.
    /// Other lines are kept as they are.
    pub fn fold(&self, out: &str) -> String {
        if self.messages.is_empty() {
            return out.to_string();
        }
        let lines: Vec<&str> = out.lines().collect();
        let heading = |l: &str| self.messages.iter().find(|(h, _, _)| h.is_match(l));
        let mut res: Vec<String> = Vec::with_capacity(lines.len());
        let mut i = 0;
        while i < lines.len() {
            let plain = strip_ansi(lines[i]);
            let Some((h, text, info)) = heading(&plain) else {
                res.push(lines[i].to_string());
                i += 1;
                continue;
            };
            let head = h.replace(&plain, "").trim_end().to_string();
            let mut msg: Option<String> = None;
            let mut notice = false;
            let mut j = i + 1;
            while j < lines.len() {
                let l = strip_ansi(lines[j]);
                let below = l.trim().is_empty() || l.starts_with(char::is_whitespace);
                if !below || heading(&l).is_some() {
                    break;
                }
                if msg.is_none()
                    && let Some(t) = text.captures(&l).and_then(|c| c.name("text"))
                {
                    msg = Some(t.as_str().trim().to_string());
                }
                notice |= info.as_ref().is_some_and(|r| r.is_match(&l));
                j += 1;
            }
            // a notice (no diagnostic's line in its block) is no finding
            if msg.is_none() && notice {
                i = j;
                continue;
            }
            res.push(match msg {
                Some(m) => format!("{head}: {m}"),
                None => head,
            });
            i = j;
        }
        let mut s = res.join("\n");
        if out.ends_with('\n') {
            s.push('\n');
        }
        s
    }
}

/// What the diagnostics of a failed run name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribution {
    /// A diagnostic that counts.
    Changed,
    /// Only other files or lines.
    Other,
    /// Only Forge's own files.
    Forge,
    /// Warnings and no error.
    Warnings,
    /// No line names a file.
    None,
}

/// `forge_attributed`: the stages whose failed runs are attributed by the files their diagnostics
/// name (lint, typecheck, a whole-project format run); anything else is not attributed.
pub fn attributed(stage: forge_packs::model::Stage, whole: bool) -> bool {
    use forge_packs::model::Stage;
    match stage {
        Stage::Lint | Stage::Typecheck => true,
        Stage::Format => whole,
        _ => false,
    }
}

fn relative(p: &str, root: &Path) -> String {
    let mut p = p.to_string();
    for r in [
        root.to_path_buf(),
        std::fs::canonicalize(root).unwrap_or_default(),
    ] {
        let prefix = format!("{}/", r.display());
        if r.as_os_str().len() > 1
            && let Some(rest) = p.strip_prefix(&prefix)
        {
            p = rest.to_string();
            break;
        }
    }
    p.strip_prefix("./").map(str::to_string).unwrap_or(p)
}

/// The changed files a diagnostic is attributed to.
pub struct Target<'a> {
    pub changed: &'a [String],
}

impl<'a> Target<'a> {
    pub fn of(c: &'a ChangeSet) -> Target<'a> {
        Target {
            changed: &c.changed,
        }
    }

    fn is_changed(&self, p: &str) -> bool {
        self.changed.iter().any(|c| c == p)
    }
}

/// `forge_diagnostics`: what a failed run's diagnostics name, and the lines that count: every
/// diagnostic in a file the change touched, whatever its line.
pub fn attribute(
    output: &str,
    root: &Path,
    target: &Target<'_>,
    warn: bool,
    f: &Formats,
) -> (Attribution, Vec<String>) {
    // the header the lines below name, by its form
    let mut hdr: Option<(usize, String)> = None;
    let (mut warned, mut erred, mut named, mut project, mut hit) =
        (false, false, false, false, false);
    let mut lines = Vec::new();
    for raw in output.lines() {
        let line = strip_ansi(raw);
        if let Some((i, p)) = f.headers.iter().enumerate().find_map(|(i, (h, _))| {
            Some((i, h.captures(&line)?.name("path")?.as_str().to_string()))
        }) {
            hdr = Some((i, p));
            continue;
        }
        let under = hdr
            .as_ref()
            .filter(|(i, _)| f.headers[*i].1.is_match(&line))
            .map(|(_, p)| p.clone());
        if under.is_none() && line.starts_with(|c: char| !c.is_whitespace()) {
            hdr = None;
        }
        let has_warning = line.contains("Warning") || line.contains("warning");
        let has_error = line.contains("Error") || line.contains("error");
        if !warn && has_warning && !has_error {
            if f.location(&LEAD.replace(&line, "")).is_some() && WARN_WORD.is_match(&line) {
                warned = true;
            }
            continue;
        }
        if (has_error || (warn && has_warning)) && !ZERO.is_match(&line) {
            erred = true;
        }
        let l = LEAD.replace(&line, "").into_owned();
        let p: String = if let Some(h) = &under {
            h.clone()
        } else if let Some((path, _, _)) = f.location(&l) {
            path.to_string()
        } else if let Some((path, error)) = f.file(&l) {
            erred |= error;
            path.to_string()
        } else {
            continue;
        };
        let p = relative(&p, root);
        named = true;
        if !p.starts_with(".forge/") && !p.starts_with(".claude/skills/forge-project/") {
            project = true;
        }
        if target.is_changed(&p) {
            hit = true;
            lines.push(if under.is_some() {
                format!("{p}:{}", l.trim_start())
            } else {
                line.clone()
            });
        }
    }
    let what = if hit {
        Attribution::Changed
    } else if named && !project {
        Attribution::Forge
    } else if named {
        Attribution::Other
    } else if warned && !erred {
        Attribution::Warnings
    } else {
        Attribution::None
    };
    (what, lines)
}

/// One diagnostic line as a key (`forge_diag_keys`): in a changed file, its path, its text after
/// the location ("path:12:5: error[x] msg" is ": error[x] msg"), the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagKey {
    pub in_changed: bool,
    pub path: String,
    pub text: String,
    pub line: String,
}

pub fn diag_keys(output: &str, root: &Path, target: &Target<'_>, f: &Formats) -> Vec<DiagKey> {
    let mut out = Vec::new();
    for raw in output.lines() {
        let line = strip_ansi(raw);
        let l = LEAD.replace(&line, "").into_owned();
        let Some((path, _, end)) = f.location(&l) else {
            continue;
        };
        let p = relative(path, root);
        let text = l[end..].replace('\t', " ");
        out.push(DiagKey {
            in_changed: target.is_changed(&p),
            path: p,
            text,
            line: raw.to_string(),
        });
    }
    out
}

/// `forge_typecheck_compare`'s count, over every error of the run (`now`): an error in a file the
/// change touched counts, whatever the base had; an error in a file it did not touch counts only
/// as far as the run now reports more of that text than the base did (`base`, whole project),
/// beyond those in the touched files (an error the change caused elsewhere, in a caller say).
/// Returns the lines that count and how many others.
pub fn compare_with_base(now: &[DiagKey], base: &[DiagKey]) -> (Vec<String>, usize) {
    let mut left: HashMap<&str, i64> = HashMap::new();
    for k in now {
        *left.entry(&k.text).or_default() += 1;
    }
    for k in base {
        *left.entry(&k.text).or_default() -= 1;
    }
    for k in now.iter().filter(|k| k.in_changed) {
        if let Some(n) = left.get_mut(k.text.as_str()) {
            *n -= 1;
        }
    }
    let mut keep: Vec<bool> = now.iter().map(|k| k.in_changed).collect();
    for (i, k) in now.iter().enumerate() {
        if !k.in_changed
            && let Some(n) = left.get_mut(k.text.as_str())
            && *n > 0
        {
            *n -= 1;
            keep[i] = true;
        }
    }
    let new: Vec<String> = now
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(d, _)| d.line.clone())
        .collect();
    let old = keep.iter().filter(|k| !**k).count();
    (new, old)
}

/// `forge_excerpt`: at most `n` lines of a failed run's output, the failure first: the run's
/// summary lines, then its failures' (the adapters' `excerpt`), else every line that says an
/// error, then the rest of the output.
pub fn excerpt(output: &str, n: usize, f: &Formats) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(|l| {
            let l = strip_ansi(l);
            if l.chars().count() > 300 {
                format!("{}...", l.chars().take(297).collect::<String>())
            } else {
                l
            }
        })
        .collect();
    if lines.len() <= n {
        return lines.join("\n");
    }
    re!(
        ANY_ERR,
        r"[Ee]rror|ERROR|FAIL|[Ff]ail(ed|ure)|[Pp]anic|Traceback|[Rr]efused"
    );
    re!(WARN, r"[Ww]arn");
    re!(ERR, r"[Ee]rror");
    let mut cls: Vec<Option<u8>> = vec![None; lines.len()];
    // the open block: its form, how many of its lines are shown, whether its frame is
    let mut blk: Option<(&Block, usize, bool)> = None;
    // each tool's failure forms' counts since its last section
    let mut counts: Vec<Vec<usize>> = f.failures.iter().map(|t| vec![0; t.len()]).collect();
    let mut have = [false; 4];
    'line: for (i, l) in lines.iter().enumerate() {
        if f.summary.iter().any(|r| r.is_match(l)) {
            cls[i] = Some(1);
            have[1] = true;
            blk = None;
            continue;
        }
        for forms in &f.failures {
            for x in forms.iter().filter(|x| x.block.is_some()) {
                if x.pattern.is_match(l) {
                    cls[i] = Some(2);
                    have[2] = true;
                    blk = x.block.as_ref().map(|b| (b, 0, false));
                    continue 'line;
                }
            }
        }
        if let Some((b, nb, frame)) = &mut blk {
            if b.until.is_match(l) {
                blk = None;
                continue;
            }
            if b.skip.as_ref().is_some_and(|r| r.is_match(l)) {
                continue;
            }
            if *nb < b.lines && (*nb == 0 || b.keep.as_ref().is_some_and(|r| r.is_match(l))) {
                cls[i] = Some(2);
                have[2] = true;
                *nb += 1;
                continue;
            }
            if !*frame
                && b.frame.as_ref().is_some_and(|r| r.is_match(l))
                && !b.frame_not.as_ref().is_some_and(|r| r.is_match(l))
            {
                cls[i] = Some(2);
                have[2] = true;
                *frame = true;
            }
            continue;
        }
        for (t, forms) in f.failures.iter().enumerate() {
            for (k, x) in forms.iter().enumerate() {
                if x.block.is_some() || !x.pattern.is_match(l) {
                    continue;
                }
                if x.most.is_some_and(|m| counts[t][k] >= m) {
                    continue;
                }
                cls[i] = Some(2);
                have[2] = true;
                if x.section {
                    counts[t].iter_mut().for_each(|c| *c = 0);
                } else {
                    counts[t][k] += 1;
                }
                continue 'line;
            }
        }
    }
    if !have[1] && !have[2] {
        for (i, l) in lines.iter().enumerate() {
            if ANY_ERR.is_match(l) && (ERR.is_match(l) || !WARN.is_match(l)) {
                cls[i] = Some(3);
            }
        }
    }
    let mut out = Vec::new();
    for c in 1..=3u8 {
        for (i, l) in lines.iter().enumerate() {
            if out.len() >= n - 1 {
                break;
            }
            if cls[i] == Some(c) {
                out.push(l.clone());
            }
        }
    }
    let shown_cls = out.len();
    let mut sep = 0;
    if shown_cls > 0 && shown_cls < n.saturating_sub(2) {
        out.push("--- output:".into());
        sep = 1;
    }
    let mut shown = shown_cls;
    for (i, l) in lines.iter().enumerate() {
        if shown + sep >= n - 1 {
            break;
        }
        if cls[i].is_none() {
            out.push(l.clone());
            shown += 1;
        }
    }
    if lines.len() > shown {
        out.push(format!("... ({} more lines)", lines.len() - shown));
    }
    out.join("\n")
}

/// `forge_prefix_paths`: the output of a run in workspace package `dir`, with the relative paths
/// that start a diagnostic or name a failing test made repository paths.
pub fn prefix_paths(output: &str, dir: &str, f: &Formats) -> String {
    let join = |rest: &str| -> String {
        let mut p = format!("{dir}/{rest}");
        // "a/../b" → "b"
        re!(UP, r"(^|/)[^/.][^/]*/\.\./");
        while UP.is_match(&p) {
            p = UP.replace(&p, "/").into_owned();
            p = p.trim_start_matches('/').to_string();
        }
        p
    };
    // where the path a line names starts: a failing test's, a location's, a file's
    let start = |line: &str| -> Option<usize> {
        if let Some(m) = f
            .tests
            .iter()
            .find_map(|re| re.captures(line).and_then(|c| c.name("path")))
            .filter(|m| !m.as_str().starts_with('/'))
        {
            return Some(m.start());
        }
        let lead = LEAD.find(line).map_or(0, |m| m.end());
        let l = &line[lead..];
        let path = match f.location(l) {
            Some((p, _, _)) => p,
            None => f.file(l)?.0,
        };
        let at = lead + (path.as_ptr() as usize - l.as_ptr() as usize);
        (!path.starts_with('/')).then_some(at)
    };
    let mut out = Vec::new();
    for raw in output.lines() {
        let line = strip_ansi(raw);
        match start(&line) {
            Some(at) => out.push(format!("{}{}", &line[..at], join(&line[at..]))),
            None => out.push(raw.to_string()),
        }
    }
    let mut s = out.join("\n");
    if output.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// A diagnostic line's location: `path:line[:col][:] rest`, or another form an adapter declares
/// (`path(line,col): rest`).
pub fn parse_location(line: &str, f: &Formats) -> Option<(String, Option<u32>, String)> {
    let l = LEAD.replace(line, "");
    let (path, ln, end) = f.location(&l)?;
    let ln: u32 = ln.parse().ok()?;
    let rest = l[end..].strip_prefix(':').unwrap_or(&l[end..]).trim_start();
    Some((path.to_string(), (ln > 0).then_some(ln), rest.to_string()))
}

/// Whether a line is an error diagnostic: it names a location and its text says `error`.
pub fn is_error_diagnostic(line: &str, f: &Formats) -> bool {
    let line = strip_ansi(line);
    parse_location(&line, f).is_some_and(|(_, _, text)| text.to_lowercase().contains("error"))
}

/// A run's output as findings of `rule`: a line naming a location is a finding there, a line
/// starting with whitespace continues the previous one, and so does any other line once a
/// finding names a location (a trailer: a tool's summary, the hint said after a ratchet's
/// findings), so it is never a finding of its own about no file, which an accept of the file
/// would not cover; before any, such a line is a finding of its own (a failure naming no file).
pub fn findings_of(output: &str, rule: &str, root: &Path, f: &Formats) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut totals: Vec<String> = Vec::new();
    for l in output.lines() {
        let l = strip_ansi(l);
        if l.trim().is_empty() {
            continue;
        }
        // a line about the whole run (a count, how to fix them all) is no finding's
        if f.totals.iter().any(|t| t.is_match(l.trim_start())) {
            totals.push(l.trim().to_string());
            continue;
        }
        let trailer = out.iter().any(|x| x.path.is_some()) && !f.names_a_file(&l);
        if (l.starts_with(char::is_whitespace) || trailer)
            && let Some(last) = out.last_mut()
        {
            last.message.push('\n');
            last.message.push_str(&l);
            continue;
        }
        match parse_location(&l, f) {
            Some((p, ln, rest)) if !rest.is_empty() => {
                out.push(Finding::error(rule, rest).at(relative(&p, root), ln));
            }
            _ => match f.file_finding(&LEAD.replace(&l, "")) {
                Some((p, text)) => {
                    out.push(Finding::error(rule, text).at(relative(&p, root), None))
                }
                None => out.push(Finding::error(rule, l)),
            },
        }
    }
    // nothing but totals: they are what the run said, not nothing
    if out.is_empty() && !totals.is_empty() {
        out.push(Finding::error(rule, totals.join("\n")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line naming no file after the findings (the ratchet's hint, a summary) is part of the
    /// last finding, not a finding about no file; before any finding names one, it stands alone.
    /// Biome's output (2.5.15, `ci`): a notice block (`  i …`) is no finding; each diagnostic
    /// is its line and message; the run's totals (`Checked …`, `Found …`) are dropped.
    #[test]
    fn biome_notices_and_totals_are_no_findings() {
        let root = Path::new("/r");
        let f = Formats::builtin();
        let out = "biome.json:1:12 deserialize ━━━━━━━━━━━━━━━━━━━━\n\n  i The configuration schema version does not match the CLI version 2.5.15\n  \n  > 1 │ {}\n\n  i Run the command biome migrate to migrate the configuration file.\n\na.ts format ━━━━━━━━━━━━━━━━━━━━\n\n  × File content differs from formatting output\n  \n    1 │ export·const·x·=·1;\n\nChecked 2 files in 7ms. No fixes applied.\nFound 2 errors.\nFound 1 info.\nci ━━━━━━━━━━━━━━━━━━━━\n";
        let found = findings_of(&f.fold(out), "typescript/format-lint", root, &f);
        let texts: Vec<String> = found.iter().map(|x| x.agent_text()).collect();
        assert_eq!(
            texts,
            ["a.ts File content differs from formatting output"],
            "{texts:?}"
        );
        // ruff's totals
        let out = "a.py:1:1: F401 `os` imported but unused\nFound 1 error.\n[*] 1 fixable with the `--fix` option.\n";
        let found = findings_of(out, "python/lint", root, &f);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].message, "F401 `os` imported but unused");
        // nothing but totals: what the run said is kept
        let found = findings_of("Found 3 errors.\n", "python/lint", root, &f);
        assert_eq!(found.len(), 1);
        // a failure's output loses the launcher's line about the run
        let out = "  1) e2e/a.spec.ts:3:1 › opens\n    Error: expect(received)\nerror: \"playwright\" exited with code 1";
        assert!(!f.without_totals(out).contains("exited with code"));
        assert!(!f.without_totals(&format!("{out}\n\n")).ends_with('\n'));
        assert_eq!(
            f.without_totals("error: \"x\" exited with code 1"),
            "error: \"x\" exited with code 1"
        );
    }

    #[test]
    fn a_trailer_belongs_to_the_last_finding() {
        let root = Path::new("/r");
        let f = Formats::builtin();
        let out = "pyproject.toml:0 addopts loses --strict-markers\npyproject.toml:0 timeout raised\nRestore it, or ask the user to accept this change.\n";
        let found = findings_of(out, "python/config-ratchet", root, &f);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found
                .iter()
                .all(|x| x.path.as_deref() == Some("pyproject.toml"))
        );
        assert_eq!(
            found[1].message,
            "timeout raised\nRestore it, or ask the user to accept this change."
        );
        let found = findings_of("config error\nsee the docs\n", "r", root, &f);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|x| x.path.is_none()));
    }

    #[test]
    fn attributes_by_file() {
        let changed = vec!["a.py".to_string()];
        let t = Target { changed: &changed };
        let root = Path::new("/r");
        let f = Formats::builtin();
        // every diagnostic of a changed file counts, whatever its line
        let out = "a.py:3:1: F401 unused\na.py:9:1: E501 long\nb.py:1:1: F401 x\n";
        let (w, l) = attribute(out, root, &t, false, &f);
        assert_eq!(w, Attribution::Changed);
        assert_eq!(l, ["a.py:3:1: F401 unused", "a.py:9:1: E501 long"]);
        let (w, _) = attribute("b.py:9:1: E501 long\n", root, &t, false, &f);
        assert_eq!(w, Attribution::Other);
        let (w, l) = attribute("/r/a.py(9,1): error TS1: x\n", root, &t, false, &f);
        assert_eq!((w, l.len()), (Attribution::Changed, 1));
        let (w, _) = attribute("a.py:3:1: warning: w\n", root, &t, false, &f);
        assert_eq!(w, Attribution::Warnings);
        let (w, _) = attribute("config error\n", root, &t, false, &f);
        assert_eq!(w, Attribution::None);
        // ESLint's stylish output
        let (w, l) = attribute("/r/a.py\n  3:5  error  bad  rule\n", root, &t, false, &f);
        assert_eq!(w, Attribution::Changed);
        assert_eq!(l, ["a.py:3:5  error  bad  rule"]);
    }

    /// The real task's case: every error in a file the change touched is reported, old or new;
    /// in a file it did not touch, only an error of a text the change caused (a caller it broke).
    #[test]
    fn every_error_in_a_changed_file_counts() {
        let k = |p: &str, t: &str, c: bool| DiagKey {
            in_changed: c,
            path: p.into(),
            text: t.into(),
            line: format!("{p}{t}"),
        };
        let bare = ": missing-type-argument dict";
        let now = vec![
            k("d", bare, true),          // an old helper in the changed file
            k("d", bare, true),          // new code
            k("e", bare, false),         // an old one in an untouched file
            k("e", ": call-arg", false), // a caller the change broke
        ];
        let base = vec![k("d", bare, true), k("e", bare, false)];
        let (new, old) = compare_with_base(&now, &base);
        assert_eq!(
            new,
            [
                "d: missing-type-argument dict",
                "d: missing-type-argument dict",
                "e: call-arg"
            ]
        );
        assert_eq!(old, 1);
    }

    #[test]
    fn excerpt_keeps_failures_first() {
        let mut out: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        out.push("FAILED tests/test_a.py::test_x - assert 1 == 2".into());
        let e = excerpt(&out.join("\n"), 15, &Formats::builtin());
        assert!(e.starts_with("FAILED tests/test_a.py::test_x"));
        assert!(e.ends_with("more lines)"));
        assert!(e.lines().count() <= 15);
    }

    #[test]
    fn locations_and_prefixes() {
        let f = Formats::builtin();
        assert_eq!(
            parse_location("src/a.ts(3,4): error TS2322: x", &f),
            Some(("src/a.ts".into(), Some(3), "error TS2322: x".into()))
        );
        assert_eq!(
            parse_location("a.py:0 is a credential file", &f),
            Some(("a.py".into(), None, "is a credential file".into()))
        );
        assert_eq!(
            prefix_paths("src/a.ts:1:2 x\nFAIL  t.test.ts > y\n", "pkg", &f),
            "pkg/src/a.ts:1:2 x\nFAIL  pkg/t.test.ts > y\n"
        );
        assert_eq!(
            prefix_paths("../b/c.py:1: x\n", "pkg/a", &f),
            "pkg/b/c.py:1: x\n"
        );
    }

    /// Every form but `path:line[:column]` is an adapter's: without the adapters, tsc's location,
    /// ruff's and Prettier's file lines and pytest's summary are plain lines.
    #[test]
    fn the_forms_are_the_adapters() {
        let none = Formats::new(&[]);
        let all = Formats::builtin();
        let changed = vec!["src/a.ts".to_string()];
        let t = Target { changed: &changed };
        let root = Path::new("/r");
        assert!(parse_location("src/a.ts(3,4): error TS2322: x", &none).is_none());
        assert!(parse_location("src/a.ts:3:4: error x", &none).is_some());
        let prettier = "Checking formatting...\n[warn] src/a.ts\n";
        assert_eq!(
            attribute(prettier, root, &t, false, &none).0,
            Attribution::None
        );
        assert_eq!(
            attribute(prettier, root, &t, false, &all),
            (Attribution::Changed, vec!["[warn] src/a.ts".to_string()])
        );
        // a workspace package's Prettier run names the package's files
        assert_eq!(
            prefix_paths("[warn] src/a.ts\nWould reformat: b.py\n", "pkg", &all),
            "[warn] pkg/src/a.ts\nWould reformat: pkg/b.py\n"
        );
        let mut out: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        out.push("E   assert 1 == 2".into());
        assert!(excerpt(&out.join("\n"), 15, &all).starts_with("E   assert"));
        assert!(excerpt(&out.join("\n"), 15, &none).starts_with("line 0"));
    }
}

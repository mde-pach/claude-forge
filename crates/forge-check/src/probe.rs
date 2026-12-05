//! What the machine's tools can do, for the person (forge-render's [`ToolProbe`]): the version
//! of each tool the checks drive, the tools they need that are missing, what the installed
//! releases cannot do, and the tool targets' audits: the project's own tool run
//! on the rule's examples, to see whether its config reports the rule's code as an error.
//!
//! Machine state: it goes to `forge apply` and `forge status`, never into the rules files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use forge_core::Note;
use forge_packs::adapter::{AuditExample, AuditRead};
use forge_packs::model::{Example, Rule, ToolTarget};
use forge_render::plan::Plan;
use forge_render::report::{AuditResult, AuditStatus, ToolProbe};

use crate::adapters::{Adapters, OpLookup, build_args, cmp_version, locate, picked};
use crate::scope::Roles;
use crate::tools::{ToolCmd, ToolResolver, check_tools, has_tool, tool_label};

/// The checker's answers about the machine's tools.
pub struct CheckerProbe {
    pub tools: Arc<dyn ToolResolver>,
}

impl CheckerProbe {
    pub fn new(tools: Arc<dyn ToolResolver>) -> CheckerProbe {
        CheckerProbe { tools }
    }
}

/// `forge_do <tool> <op>` uses in a command: (tool, op).
fn do_uses(command: &str) -> Vec<(String, String)> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\bforge_do\s+([A-Za-z0-9_.-]+)\s+([A-Za-z0-9_-]+)").expect("regex")
    });
    RE.captures_iter(command)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .collect()
}

fn major_minor(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}

impl ToolProbe for CheckerProbe {
    fn version(&self, repo: &Path, tool: &str) -> Option<String> {
        let name = picked(tool, repo, self.tools.as_ref());
        let a = Adapters::of(repo).get(&name)?;
        locate(&a, self.tools.as_ref(), repo, repo)
            .ok()
            .map(|(_, v)| v)
    }

    fn audit(
        &self,
        repo: &Path,
        rule: &Rule,
        target: &ToolTarget,
        dir: &str,
    ) -> Option<AuditResult> {
        let mut r = audit_target(self.tools.as_ref(), repo, rule, target, dir);
        if !dir.is_empty() {
            r.dir = Some(dir.to_string());
        }
        Some(r)
    }

    fn missing_tools(&self, plan: &Plan) -> Vec<String> {
        let root = &plan.base;
        let mut out: Vec<String> = Vec::new();
        let mut push = |s: String| {
            if !out.contains(&s) {
                out.push(s);
            }
        };
        for st in &plan.active {
            for c in &st.checks {
                let commands: Vec<&str> = c.target.commands().collect();
                for t in check_tools(root, &commands) {
                    match &c.dirs {
                        Some(dirs) => {
                            for d in dirs {
                                if !has_tool(self.tools.as_ref(), root, &root.join(d), &t) {
                                    push(format!("{} ({d})", tool_label(root, &t)));
                                }
                            }
                        }
                        None => {
                            if !has_tool(self.tools.as_ref(), root, root, &t) {
                                push(tool_label(root, &t));
                            }
                        }
                    }
                }
            }
        }
        // the tools the typed rules' engines run (their adapters' `types_engine`)
        let adapters = Adapters::of(root);
        for engine in typed_engines(plan) {
            if let Some(a) = adapters.types_engine(engine)
                && !out.iter().any(|t| *t == a.tool)
                && let Some(pin) = &a.pinned
                && self.tools.pinned(&a.tool, pin).is_err()
            {
                out.push(format!("{} (types engine)", a.tool));
            }
        }
        out
    }

    fn tool_versions(&self, plan: &Plan) -> Vec<String> {
        let root = &plan.base;
        // tool → (op, rule) uses, in order of first use
        let mut uses: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for st in &plan.active {
            for c in &st.checks {
                for cmd in c.target.commands() {
                    for (tool, op) in do_uses(cmd) {
                        let u = (op, st.rule.id.clone());
                        match uses.iter_mut().find(|(t, _)| *t == tool) {
                            Some((_, v)) => {
                                if !v.contains(&u) {
                                    v.push(u)
                                }
                            }
                            None => uses.push((tool, vec![u])),
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (tool, ops) in uses {
            if !has_tool(self.tools.as_ref(), root, root, &tool) {
                continue;
            }
            let name = picked(&tool, root, self.tools.as_ref());
            let Some(a) = Adapters::of(root).get(&name) else {
                continue;
            };
            let version = match locate(&a, self.tools.as_ref(), root, root) {
                Ok((_, v)) => v,
                Err(_) => {
                    out.push(format!("{name}: its version could not be read"));
                    continue;
                }
            };
            let mut ids: Vec<&str> = ops.iter().map(|(_, r)| r.as_str()).collect();
            ids.dedup();
            if let Some((op, _)) = ops.first()
                && let OpLookup::NotCovered { first } = a.lookup(&version, op)
            {
                out.push(format!(
                    "{name} {version}: no Forge adapter covers it (Forge drives {name} {first} and later): {} not enforced",
                    ids.join(", ")
                ));
                continue;
            }
            if cmp_version(&major_minor(&a.verified), &major_minor(&version)).is_lt() {
                out.push(format!(
                    "{name} {version} is newer than the releases Forge's adapter was proven on (up to {v}): driven as {v}",
                    v = a.verified
                ));
            }
            for (op, rule) in &ops {
                if let OpLookup::Cannot { need } = a.lookup(&version, op) {
                    let need = need
                        .map(|n| format!(" (it needs {name} {n} or later)"))
                        .unwrap_or_default();
                    out.push(format!(
                        "{name} {version} cannot {op}{need}: {rule} not enforced"
                    ));
                }
            }
        }
        out
    }

    fn notes(&self, _plan: &Plan) -> Vec<Note> {
        Vec::new()
    }
}

/// The tools a check command runs (`forge_do <tool> <op>`).
pub fn do_tools(command: &str) -> Vec<String> {
    do_uses(command).into_iter().map(|(t, _)| t).collect()
}

/// The tools the plan's active checks run (`forge_do <tool> <op>`).
pub fn run_tools(plan: &Plan) -> BTreeSet<String> {
    plan.active
        .iter()
        .flat_map(|st| &st.checks)
        .flat_map(|c| c.target.commands())
        .flat_map(|cmd| do_uses(cmd).into_iter().map(|(t, _)| t))
        .collect()
}

/// Forge's pinned tools (adapters with a `pinned` version) the plan's checks run — by
/// `forge_do <tool>`, `forge_pinned <tool>`, a `forge_<tool>` builtin or by name — and the
/// Python types engine's tool when a Python rule asks for types: what `forge apply` installs.
pub fn pinned_tools(plan: &Plan) -> Vec<String> {
    static WORDS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\bforge_(?:do|pinned)\s+([A-Za-z0-9_.-]+)|\bforge_([a-z_]+)|([A-Za-z0-9_.-]+)",
        )
        .expect("regex")
    });
    let adapters = Adapters::of(&plan.base);
    let pinned: Vec<String> = adapters
        .all()
        .unwrap_or_default()
        .into_iter()
        .filter(|a| {
            // a fallback runs where the project does not configure the tool, or does not install it
            a.pinned.is_some() || a.fallback.is_some()
        })
        .map(|a| a.tool.clone())
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: &str| {
        if pinned.iter().any(|p| p == t) && !out.iter().any(|o| o == t) {
            out.push(t.to_string());
        }
    };
    for st in &plan.active {
        for c in &st.checks {
            for cmd in c.target.commands() {
                for cap in WORDS.captures_iter(cmd) {
                    if let Some(m) = cap.get(1).or(cap.get(3)) {
                        add(m.as_str());
                    } else if let Some(m) = cap.get(2) {
                        add(&m.as_str().replace('_', "-"));
                    }
                }
            }
        }
        if st
            .astgrep
            .as_ref()
            .is_some_and(|a| a.target.where_.is_some())
            && let Some(e) = forge_packs::language::engine(st.rule.scope.language.as_str())
                .and_then(|e| adapters.types_engine(e))
        {
            add(&e.tool);
        }
    }
    out
}

// ------------------------------------------------------------------------------- audits

/// A tool rule's examples: code in the rule's scope, or a one-file fixture (its path).
/// A tool example: one file's text (at the rule's example path, or at its own `path`), or a
/// fixture of several files that reference each other (an import cycle), written together.
enum ToolExample {
    One(String, Option<String>),
    Many(Vec<(String, String)>),
}

fn tool_examples(rule: &Rule, matching: bool) -> Vec<ToolExample> {
    let ex = rule.examples.as_ref().and_then(|e| {
        if matching {
            e.match_.as_ref()
        } else {
            e.no_match.as_ref()
        }
    });
    ex.into_iter()
        .flatten()
        .filter_map(|e| match e {
            Example::Code(c) => Some(ToolExample::One(c.clone(), None)),
            Example::Fixture(f) if f.head.is_none() && f.files.len() == 1 => {
                let (p, c) = f.files.iter().next()?;
                Some(ToolExample::One(c.clone(), Some(p.clone())))
            }
            Example::Fixture(f) if f.head.is_none() => Some(ToolExample::Many(
                f.files
                    .iter()
                    .map(|(p, c)| (p.clone(), c.clone()))
                    .collect(),
            )),
            _ => None,
        })
        .collect()
}

/// The types engine slots of the active rules with a `where` (the language table's `types`).
fn typed_engines(plan: &Plan) -> Vec<&'static str> {
    let mut out = Vec::new();
    for st in &plan.active {
        if st
            .astgrep
            .as_ref()
            .is_some_and(|a| a.target.where_.is_some())
            && let Some(e) = forge_packs::language::engine(st.rule.scope.language.as_str())
            && !out.contains(&e)
        {
            out.push(e);
        }
    }
    out
}

/// A concrete relative path inside the rule's scope for an example file (`examplePath`).
pub fn example_path(rule: &Rule, stem: &str) -> String {
    let files = rule.scope.files.clone().unwrap_or_default();
    let globs = Roles::defaults().expand(&files);
    let ext = forge_packs::language::example_ext(rule.scope.language.as_str());
    let Some(glob) = globs.iter().find(|g| !g.starts_with('!')) else {
        return format!("{stem}{ext}");
    };
    let re = |p: &str| regex::Regex::new(p).expect("regex");
    let mut p = re(r"\{([^,}]*)[^}]*\}")
        .replace_all(glob, "$1")
        .into_owned();
    p = re(r"\.\*$").replace(&p, ext.as_str()).into_owned();
    p = re(r"(^|/)\*\*/").replace_all(&p, "$1").into_owned();
    p = p.replace("**", stem).replace('*', stem).replace('?', "x");
    p = re(r"\[(!?)(.)[^\]]*\]")
        .replace_all(&p, |c: &regex::Captures| {
            if &c[1] == "!" {
                "x".to_string()
            } else {
                c[2].to_string()
            }
        })
        .into_owned();
    if p.ends_with('/') {
        p.push_str(stem);
    }
    let base = p.rsplit('/').next().unwrap_or(&p);
    if !re(r"\.[A-Za-z0-9]+$").is_match(base) {
        p.push_str(&ext);
    }
    p
}

/// A file stem no other audit uses (audits run in parallel); `n` is the example's rank.
fn stem_of(n: usize) -> String {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("forge_audit_{}_{seq}_{n}", std::process::id())
}

fn example_rel(rule: &Rule, path: Option<&str>, n: usize) -> String {
    let Some(path) = path else {
        return example_path(rule, &stem_of(n));
    };
    let (dir, name) = match path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, path),
    };
    let rel = format!(
        "{}{}",
        stem_of(n),
        name.find('.').map(|i| &name[i..]).unwrap_or("")
    );
    match dir {
        Some(d) => format!("{d}/{rel}"),
        None => rel,
    }
}

/// Temporary files inside the project, removed (with the directories made for them) on drop.
struct TempFiles {
    created: Vec<PathBuf>,
}

impl TempFiles {
    fn write(dir: &Path, files: &[(&str, &str)]) -> Option<TempFiles> {
        let mut t = TempFiles {
            created: Vec::new(),
        };
        for (rel, text) in files {
            let abs = dir.join(rel);
            if abs.exists() {
                return None;
            }
            let mut missing = Vec::new();
            let mut d = abs.parent()?.to_path_buf();
            while !d.exists() {
                missing.push(d.clone());
                d = d.parent()?.to_path_buf();
            }
            for m in missing.into_iter().rev() {
                std::fs::create_dir(&m).ok()?;
                t.created.push(m);
            }
            std::fs::write(&abs, text).ok()?;
            t.created.push(abs);
        }
        Some(t)
    }
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        for p in self.created.iter().rev() {
            let _ = std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p));
        }
    }
}

struct ToolRun {
    stdout: String,
    stderr: String,
}

fn run(cmd: &ToolCmd, args: &[String], cwd: &Path, input: Option<&str>) -> Option<ToolRun> {
    use std::io::Write;
    let mut c = Command::new(&cmd.argv[0]);
    c.args(&cmd.argv[1..])
        .args(args)
        .current_dir(cwd)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().ok()?;
    if let (Some(i), Some(mut sin)) = (input, child.stdin.take()) {
        let i = i.to_string();
        std::thread::spawn(move || {
            let _ = sin.write_all(i.as_bytes());
        });
    }
    let out = child.wait_with_output().ok()?;
    Some(ToolRun {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Fails,
    Warning,
    Absent,
}

fn judge(expects: &str, diags: &[(String, bool)]) -> Verdict {
    let mine: Vec<&(String, bool)> = diags.iter().filter(|(id, _)| id == expects).collect();
    if mine.is_empty() {
        Verdict::Absent
    } else if mine.iter().any(|(_, error)| *error) {
        Verdict::Fails
    } else {
        Verdict::Warning
    }
}

/// Why an audit's output was not judged: a skip of the report's (said), or output that is not
/// the report.
#[derive(Debug, PartialEq, Eq)]
enum Unread {
    Said(String),
    Unreadable,
}

/// Whether the run reported `expects`, and at which level, read as the adapter's `report`
/// says (§11.2): each diagnostic a `code`, an error or (under its `severity`) a warning.
fn verdict(report: &AuditRead, name: &str, expects: &str, r: &ToolRun) -> Result<Verdict, Unread> {
    use forge_packs::reader::ReaderFormat;
    let mut items: Vec<std::collections::BTreeMap<String, String>> = Vec::new();
    if report.format == ReaderFormat::Json {
        let Some(spec) = &report.json else {
            return Err(Unread::Unreadable);
        };
        let doc =
            crate::jsonread::document(&r.stdout, &spec.items).map_err(|_| Unread::Unreadable)?;
        let patterns: Vec<(regex::Regex, &forge_packs::reader::LinePattern)> = report
            .read
            .iter()
            .filter_map(|p| regex::Regex::new(&p.pattern).ok().map(|re| (re, p)))
            .collect();
        for item in crate::jsonread::items(&doc, spec, &|t| t.to_string(), &|_, _| None) {
            let fields = if patterns.is_empty() {
                item.fields
            } else {
                match crate::jsonread::matched(&patterns, item.fields) {
                    Some((f, _)) => f,
                    None => continue,
                }
            };
            items.push(fields);
        }
    } else {
        for l in format!("{}{}", r.stdout, r.stderr).lines() {
            for p in &report.read {
                let Ok(re) = regex::Regex::new(&p.pattern) else {
                    continue;
                };
                for c in re.captures_iter(l) {
                    let mut f = std::collections::BTreeMap::new();
                    for n in re.capture_names().flatten() {
                        if let Some(m) = c.name(n) {
                            f.insert(n.to_string(), m.as_str().to_string());
                        }
                    }
                    items.push(f);
                }
            }
        }
    }
    let mut diags: Vec<(String, bool)> = Vec::new();
    for mut f in items {
        f.insert("tool".into(), name.to_string());
        for sk in &report.skips {
            let on = crate::jsonread::render(&sk.on, &f);
            if regex::Regex::new(&sk.pattern).is_ok_and(|re| re.is_match(&on)) {
                return Err(Unread::Said(crate::jsonread::render(&sk.says, &f)));
            }
        }
        let error = match &report.severity {
            None => true,
            Some(sev) => match sev.of(f.get(&sev.field).map(String::as_str)) {
                Some(e) => e,
                None => continue,
            },
        };
        diags.push((f.get("code").cloned().unwrap_or_default(), error));
    }
    Ok(judge(expects, &diags))
}

fn first_line(s: &str) -> String {
    let l = s.lines().next().unwrap_or("");
    if l.chars().count() > 60 {
        format!("{}...", l.chars().take(57).collect::<String>())
    } else {
        l.to_string()
    }
}

/// A fixture of several files, written under a directory of its own inside the rule's scope
/// (their paths kept, so they can import each other) and run together: only a tool whose audit
/// takes `files` runs such an example (one on stdin, or one file per config, cannot).
#[allow(clippy::too_many_arguments)]
fn run_many(
    example: &AuditExample,
    cmd: &ToolCmd,
    words: &str,
    extra: &[String],
    dir: &Path,
    rule: &Rule,
    files: &[(String, String)],
    n: usize,
) -> Option<ToolRun> {
    if *example != AuditExample::Files {
        return None;
    }
    let stem = stem_of(n);
    let base = example_path(rule, &stem);
    let root = match base.rsplit_once('/') {
        Some((d, _)) => format!("{d}/{stem}"),
        None => stem,
    };
    let rels: Vec<String> = files.iter().map(|(p, _)| format!("{root}/{p}")).collect();
    let pairs: Vec<(&str, &str)> = rels
        .iter()
        .zip(files)
        .map(|(r, (_, c))| (r.as_str(), c.as_str()))
        .collect();
    let _files = TempFiles::write(dir, &pairs)?;
    let mut args = build_args(words, &rels);
    args.extend(extra.iter().cloned());
    run(cmd, &args, dir, None)
}

/// Runs the tool on one example, handed to it as its audit's `example` says.
#[allow(clippy::too_many_arguments)]
fn run_example(
    example: &AuditExample,
    cmd: &ToolCmd,
    words: &str,
    extra: &[String],
    dir: &Path,
    rel: &str,
    code: &str,
    n: usize,
) -> Option<ToolRun> {
    match example {
        AuditExample::Stdin => {
            let mut args = build_args(words, &[rel.to_string()]);
            args.extend(extra.iter().cloned());
            run(cmd, &args, dir, Some(code))
        }
        AuditExample::Config(c) => {
            let cfg = c.file.replace("{stem}", &stem_of(n));
            let text = c.text.replace("{file}", rel);
            let _files = TempFiles::write(dir, &[(rel, code), (&cfg, &text)])?;
            run(
                cmd,
                &build_args(words, std::slice::from_ref(&cfg)),
                dir,
                None,
            )
        }
        AuditExample::File | AuditExample::Files => {
            let _files = TempFiles::write(dir, &[(rel, code)])?;
            let mut args = build_args(words, &[rel.to_string()]);
            args.extend(extra.iter().cloned());
            run(cmd, &args, dir, None)
        }
    }
}

/// §11: every match example fails the tool's run on the expected diagnostic; no no_match
/// example reports it. `dir`: the workspace package whose config is audited ("" the root).
pub fn audit_target(
    tools: &dyn ToolResolver,
    repo: &Path,
    rule: &Rule,
    t: &ToolTarget,
    dir: &str,
) -> AuditResult {
    let name = t.tool.as_str();
    let cwd = if dir.is_empty() {
        repo.to_path_buf()
    } else {
        repo.join(dir)
    };
    let result =
        |status: AuditStatus, detail: Option<String>, snippet: Option<String>| AuditResult {
            rule: rule.id.clone(),
            tool: name.to_string(),
            expects: t.expects.clone(),
            status,
            dir: None,
            detail,
            snippet,
        };
    let Some((a, audit)) = Adapters::of(repo)
        .get(name)
        .and_then(|a| a.audit.clone().map(|au| (a, au)))
    else {
        return result(
            AuditStatus::Unavailable,
            Some(format!("Forge has no adapter for {name}")),
            None,
        );
    };
    let (cmd, version) = match locate(&a, tools, repo, &cwd) {
        Ok(x) => x,
        Err(why) => {
            let detail = if a.pinned.is_some() {
                format!("{why} (Forge runs its pinned {name})")
            } else if crate::adapters::fallback_pin(&a, &cwd, repo).is_some() {
                format!(
                    "{why} (Forge runs its pinned {name} where the project does not configure it)"
                )
            } else if why.ends_with("is not installed") {
                // where the project installs tools: its environments' executables
                let data = crate::environment::data();
                let dirs: Vec<String> = data
                    .environments()
                    .iter()
                    .map(|(_, e)| e.bin_dir())
                    .collect();
                let own = a
                    .environment
                    .as_ref()
                    .and_then(|eco| data.environment(eco.as_str()))
                    .map(|e| format!(" or the project's {} environment", e.label))
                    .unwrap_or_default();
                format!(
                    "{name} is configured but not installed ({}{own})",
                    dirs.join(", ")
                )
            } else {
                why
            };
            return result(AuditStatus::Skipped, Some(detail), None);
        }
    };
    let op = audit.op.as_str();
    let words = match a.lookup(&version, op) {
        OpLookup::Args(w) => w,
        OpLookup::NotCovered { first } => {
            return result(
                AuditStatus::Unavailable,
                Some(format!(
                    "no Forge adapter covers {name} {version} (Forge drives {name} {first} and later)"
                )),
                None,
            );
        }
        OpLookup::Cannot { need } => {
            return result(
                AuditStatus::Unavailable,
                Some(format!(
                    "{name} {version} cannot {op} (it needs {name} {} or later)",
                    need.as_deref().unwrap_or("a newer release")
                )),
                None,
            );
        }
    };
    if a.pinned.is_none()
        && let Some(h) = a.codes.as_ref().and_then(|c| c.history.get(&t.expects))
        && cmp_version(&version, &h.since).is_lt()
    {
        return result(
            AuditStatus::Unavailable,
            Some(format!(
                "{} needs {name} ≥ {}; this project has {version}",
                t.expects, h.since
            )),
            None,
        );
    }
    // the project's config decides (it includes Forge's settings, §11.1), with this person's own
    // layer where they have one, as Forge's runs read it; a snippet is shown as written for the
    // file it uses
    let extra: Vec<String> = crate::adapters::local_args(&a, repo, &cwd);
    let mut snippet = t.snippet.clone();
    let found = a
        .config
        .as_ref()
        .and_then(|c| forge_detect::place::tool_config(c, &cwd, repo));
    if let (Some(forge_detect::place::ConfigFound::File(_)), Some(c)) = (&found, &a.config)
        && c.unprefixed
        && let Some(table) = c.places.iter().find_map(|p| p.table.as_ref())
    {
        snippet = snippet.replace(&format!("[{table}."), "[");
    }
    // the config the tool runs with: the code on, at a level that blocks
    if let Some(eff) = &audit.effective {
        match effective_on(&a, eff, &cmd, &version, repo, &cwd, rule, &t.expects) {
            Ok(true) => {}
            Ok(false) => {
                return result(
                    AuditStatus::Unsatisfied,
                    Some(format!(
                        "not on at a level that blocks in the config {name} runs with here: the project's config switches it off, or does not include Forge's settings (forge apply says what to change)"
                    )),
                    None,
                );
            }
            Err(why) => return result(AuditStatus::Skipped, Some(why), None),
        }
    }
    let matching = tool_examples(rule, true);
    let not_matching = tool_examples(rule, false);
    if matching.is_empty() {
        return match audit.effective {
            Some(_) => result(AuditStatus::Satisfied, None, None),
            None => result(
                AuditStatus::Skipped,
                Some("the rule has no match examples".into()),
                None,
            ),
        };
    }
    let mut n = 0;
    let mut seen = BTreeSet::new();
    for (expect_match, ex) in matching
        .iter()
        .map(|e| (true, e))
        .chain(not_matching.iter().map(|e| (false, e)))
    {
        let (shown, r) = match ex {
            ToolExample::One(code, path) => {
                let rel = example_rel(rule, path.as_deref(), n);
                n += 1;
                if !seen.insert(rel.clone()) {
                    continue;
                }
                let shown = match path {
                    Some(p) => format!("{p}: {code}"),
                    None => code.clone(),
                };
                (
                    shown,
                    run_example(&audit.example, &cmd, &words, &extra, &cwd, &rel, code, n),
                )
            }
            ToolExample::Many(files) => {
                n += 1;
                let shown = files
                    .iter()
                    .map(|(p, c)| format!("{p}: {}", first_line(c)))
                    .collect::<Vec<_>>()
                    .join(", ");
                (
                    shown,
                    run_many(&audit.example, &cmd, &words, &extra, &cwd, rule, files, n),
                )
            }
        };
        let Some(r) = r else {
            return result(
                AuditStatus::Skipped,
                Some(format!("{name} could not run on the examples")),
                None,
            );
        };
        let v = match verdict(&audit.report, name, &t.expects, &r) {
            Ok(v) => v,
            Err(e) => {
                let said = if let Unread::Said(e) = e {
                    Some(e)
                } else {
                    format!("{}{}", r.stdout, r.stderr)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty() && !l.chars().all(|c| "━─-".contains(c)))
                        .map(str::to_string)
                };
                return result(
                    AuditStatus::Skipped,
                    Some(format!(
                        "could not read {name}'s output{}",
                        said.map(|s| format!(": {}", first_line(&s)))
                            .unwrap_or_default()
                    )),
                    None,
                );
            }
        };
        let snippet = Some(snippet.clone());
        if expect_match {
            match v {
                Verdict::Absent => {
                    return result(
                        AuditStatus::Unsatisfied,
                        Some(format!(
                            "{} not reported for: {}",
                            t.expects,
                            first_line(&shown)
                        )),
                        snippet,
                    );
                }
                Verdict::Warning => {
                    return result(
                        AuditStatus::Unsatisfied,
                        Some(format!(
                            "{} is only a warning in your {name} config, and Forge's checks do not block on warnings (e.g. {})",
                            t.expects,
                            first_line(&shown)
                        )),
                        snippet,
                    );
                }
                Verdict::Fails => {}
            }
        } else if v != Verdict::Absent {
            return result(
                AuditStatus::Unsatisfied,
                Some(format!(
                    "{} reported for a no_match example: {}",
                    t.expects,
                    first_line(&shown)
                )),
                snippet,
            );
        }
    }
    result(AuditStatus::Satisfied, None, None)
}

/// Whether `code` is on, at a level that blocks, in the config the tool runs with in `cwd`: as
/// its `effective` operation prints it, or as Forge reads it from the project's config and the
/// files it includes.
#[allow(clippy::too_many_arguments)]
fn effective_on(
    a: &forge_packs::adapter::Adapter,
    eff: &forge_packs::adapter::Effective,
    cmd: &ToolCmd,
    version: &str,
    repo: &Path,
    cwd: &Path,
    rule: &Rule,
    code: &str,
) -> Result<bool, String> {
    let name = &a.tool;
    let config: serde_json::Value = match &eff.op {
        Some(op) => {
            let words = match a.lookup(version, op) {
                OpLookup::Args(w) => w,
                _ => {
                    return Err(format!(
                        "{name} {version} cannot print the config it runs with"
                    ));
                }
            };
            let rel = example_path(rule, &stem_of(0));
            let _files = if words.contains("{args}") {
                Some(
                    TempFiles::write(cwd, &[(rel.as_str(), "")])
                        .ok_or_else(|| format!("{name}: could not write {rel}"))?,
                )
            } else {
                None
            };
            let mut args = build_args(&words, std::slice::from_ref(&rel));
            args.extend(crate::adapters::local_args(a, repo, cwd));
            let r = run(cmd, &args, cwd, None)
                .ok_or_else(|| format!("{name} could not print its config"))?;
            if let Some(tx) = &eff.text {
                let re = regex::Regex::new(&tx.code).map_err(|e| e.to_string())?;
                let mut inside = false;
                for l in r.stdout.lines() {
                    let t = l.trim();
                    if !inside {
                        inside = t.starts_with(&tx.after);
                        continue;
                    }
                    if t.starts_with(&tx.until) {
                        break;
                    }
                    if re
                        .captures(t)
                        .is_some_and(|c| c.name("code").is_some_and(|m| m.as_str() == code))
                    {
                        return Ok(true);
                    }
                }
                return Ok(false);
            }
            serde_json::from_str(&r.stdout).map_err(|_| {
                format!(
                    "could not read the config {name} prints: {}",
                    first_line(&format!("{}{}", r.stderr, r.stdout))
                )
            })?
        }
        None => {
            let c = a
                .config
                .as_ref()
                .ok_or_else(|| format!("Forge does not know where {name} is configured"))?;
            let found = crate::adapters::local_config(a, repo, cwd)
                .map(|f| (f, None))
                .or_else(|| forge_detect::place::tool_config_file(c, cwd, repo));
            match found {
                Some((file, table)) => read_chain(a, &file, table.as_deref(), 0)
                    .ok_or_else(|| format!("could not read {}", file.display()))?,
                None => return Ok(false),
            }
        }
    };
    for at in &eff.at {
        let re = regex::Regex::new(&at.code).map_err(|e| e.to_string())?;
        let Some(caps) = re.captures(code) else {
            continue;
        };
        for p in &at.pointers {
            let mut ptr = p.clone();
            for n in re.capture_names().flatten() {
                if let Some(m) = caps.name(n) {
                    ptr = ptr.replace(
                        &format!("{{{n}}}"),
                        &m.as_str().replace('~', "~0").replace('/', "~1"),
                    );
                }
            }
            if let Some(v) = config.pointer(&ptr) {
                let level = match v {
                    serde_json::Value::Array(items) => items.first().unwrap_or(v),
                    serde_json::Value::Object(o) => o.get("level").unwrap_or(v),
                    _ => v,
                };
                return Ok(eff.on.contains(level));
            }
        }
        return Ok(false);
    }
    Err(format!("Forge does not know where {name} keeps {code}"))
}

/// A config file read as JSON (TOML too; a shared file's `table` taken out), with the files it
/// includes (the adapter's `forge_config.include` key, relative paths only) under it: theirs
/// first, in order, then its own settings, objects merged deeply.
fn read_chain(
    a: &forge_packs::adapter::Adapter,
    file: &Path,
    table: Option<&str>,
    depth: usize,
) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut v: serde_json::Value = if file.extension().is_some_and(|e| e == "toml") {
        serde_json::to_value(text.parse::<toml::Table>().ok()?).ok()?
    } else {
        serde_json::from_str(&text).ok()?
    };
    if let Some(t) = table {
        v = v.pointer(&format!("/{}", t.replace('.', "/")))?.clone();
    }
    let key = a
        .forge_config
        .as_ref()
        .and_then(|f| f.include.as_ref())
        .and_then(|i| i.key.as_deref());
    let mut out = serde_json::Value::Object(serde_json::Map::new());
    if let (Some(key), true) = (key, depth < 8) {
        let named: Vec<String> = match v.get(key) {
            Some(serde_json::Value::String(s)) => vec![s.clone()],
            Some(serde_json::Value::Array(items)) => items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        };
        let dir = file.parent()?;
        for n in named.iter().filter(|n| n.starts_with('.')) {
            if let Some(ext) = read_chain(a, &dir.join(n), None, depth + 1) {
                merge_json(&mut out, ext);
            }
        }
    }
    merge_json(&mut out, v);
    Some(out)
}

fn merge_json(into: &mut serde_json::Value, from: serde_json::Value) {
    match (into, from) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (k, v) in b {
                match a.get_mut(&k) {
                    Some(x) if x.is_object() && v.is_object() => merge_json(x, v),
                    _ => {
                        a.insert(k, v);
                    }
                }
            }
        }
        (into, from) => *into = from,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(files: &[&str], lang: &str) -> Rule {
        serde_json::from_value(serde_json::json!({
            "id": "t/r", "description": "Do not.",
            "scope": {"language": lang, "files": files},
            "enforce": [{"target": "tool", "tool": "ruff", "expects": "S307", "snippet": "x"}],
        }))
        .unwrap()
    }

    #[test]
    fn example_paths_are_in_scope() {
        assert_eq!(
            example_path(&rule(&["app/**/*.py"], "python"), "s"),
            "app/s.py"
        );
        assert_eq!(example_path(&rule(&[], "python"), "s"), "s.py");
        assert_eq!(
            example_path(&rule(&["src/**/*.{ts,tsx}"], "typescript"), "s"),
            "src/s.ts"
        );
    }

    #[test]
    fn forge_do_uses() {
        assert_eq!(
            do_uses("forge_do ruff lint {files} && forge_do biome format-check"),
            [
                ("ruff".to_string(), "lint".to_string()),
                ("biome".to_string(), "format-check".to_string())
            ]
        );
    }

    #[test]
    fn verdicts() {
        let r = ToolRun {
            stdout: r#"[{"code": "S307"}]"#.into(),
            stderr: String::new(),
        };
        let report = |tool: &str| {
            forge_packs::adapter::Adapter::builtin(tool)
                .and_then(|a| a.audit.clone())
                .expect("an audit")
                .report
        };
        assert_eq!(
            verdict(&report("ruff"), "ruff", "S307", &r),
            Ok(Verdict::Fails)
        );
        assert_eq!(
            verdict(&report("ruff"), "ruff", "S101", &r),
            Ok(Verdict::Absent)
        );
        let r = ToolRun {
            stdout: r#"{"diagnostics": [{"category": "lint/x", "severity": "warning"}]}"#.into(),
            stderr: String::new(),
        };
        assert_eq!(
            verdict(&report("biome"), "biome", "lint/x", &r),
            Ok(Verdict::Warning)
        );
        let r = ToolRun {
            stdout: r#"[{"messages": [{"ruleId": "no-x", "severity": 2}, {"ruleId": "no-y", "severity": 1}]}]"#.into(),
            stderr: String::new(),
        };
        let eslint = report("eslint");
        assert_eq!(verdict(&eslint, "eslint", "no-x", &r), Ok(Verdict::Fails));
        assert_eq!(verdict(&eslint, "eslint", "no-y", &r), Ok(Verdict::Warning));
        let r = ToolRun {
            stdout: r#"[{"messages": [{"ruleId": null, "fatal": true, "severity": 2, "message": "Parsing error: x"}]}]"#.into(),
            stderr: String::new(),
        };
        assert_eq!(
            verdict(&eslint, "eslint", "no-x", &r),
            Err(Unread::Said(
                "eslint could not parse the example: Parsing error: x".into()
            ))
        );
        let r = ToolRun {
            stdout: r#"[{"check_name": "invalid-argument-type", "severity": "major"}, {"check_name": "possibly-unresolved-reference", "severity": "minor"}]"#.into(),
            stderr: String::new(),
        };
        let ty = report("ty");
        assert_eq!(
            verdict(&ty, "ty", "invalid-argument-type", &r),
            Ok(Verdict::Fails)
        );
        assert_eq!(
            verdict(&ty, "ty", "possibly-unresolved-reference", &r),
            Ok(Verdict::Warning)
        );
        let r = ToolRun {
            stdout: "a.ts(1,7): error TS7006: Parameter 'x' implicitly has an 'any' type.\n".into(),
            stderr: String::new(),
        };
        let tsc = report("tsc");
        assert_eq!(verdict(&tsc, "tsc", "TS7006", &r), Ok(Verdict::Fails));
        assert_eq!(verdict(&tsc, "tsc", "TS7030", &r), Ok(Verdict::Absent));
        // oxlint fails Forge's run on a warning too (--deny-warnings): both are errors
        let r = ToolRun {
            stdout: r#"{ "diagnostics": [{"message": "m","code": "eslint(no-console)","severity": "warning"},
{"message": "m","code": "typescript(no-floating-promises)","severity": "error"}],
              "number_of_files": 1 }"#
                .into(),
            stderr: String::new(),
        };
        let oxlint = report("oxlint");
        assert_eq!(
            verdict(&oxlint, "oxlint", "eslint(no-console)", &r),
            Ok(Verdict::Fails)
        );
        assert_eq!(
            verdict(&oxlint, "oxlint", "typescript(no-floating-promises)", &r),
            Ok(Verdict::Fails)
        );
        assert_eq!(
            verdict(&oxlint, "oxlint", "eslint(no-eval)", &r),
            Ok(Verdict::Absent)
        );
        let r = ToolRun {
            stdout: r#"{ "diagnostics": [{"message": "Unexpected token","severity": "error","filename": "a.ts"}] }"#
                .into(),
            stderr: String::new(),
        };
        assert_eq!(
            verdict(&oxlint, "oxlint", "eslint(no-console)", &r),
            Err(Unread::Said(
                "oxlint could not parse the example: Unexpected token".into()
            ))
        );
        assert_eq!(
            verdict(
                &report("ruff"),
                "ruff",
                "S101",
                &ToolRun {
                    stdout: "error: x".into(),
                    stderr: String::new()
                }
            ),
            Err(Unread::Unreadable)
        );
    }
}

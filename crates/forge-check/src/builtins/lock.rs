//! Derived lock files kept in sync with their manifest (§10.5), as the builtin data `lock`
//! describes each package manager's: `forge_lock <tool>` keeps the tool's lock in sync through
//! its adapter (uv's `uv.lock`, the JavaScript package managers' locks); `forge_lock` alone asks
//! a changed manifest's lock (the ranked locks' manifests: package.json) for changed lines naming
//! each changed dependency, where no active check keeps that lock in sync.

use std::io::Write;
use std::path::{Path, PathBuf};

use forge_core::builtin::{BuiltinCtx, Scope};
use forge_core::{Finding, Note, NoteKind, Report};

use super::{AdapterTools, BuiltinTools, CheckCtx, Invocation, Registry, RunMode, ToolRun, finish};

pub(super) fn register(r: &mut Registry) {
    r.register_raw("lock", forge_lock);
}

/// `forge_lock [tool]`, with the project's tools through the checker's adapters.
fn forge_lock(inv: &Invocation<'_>, out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    let tools = AdapterTools::new(inv.tools.clone(), Default::default());
    let run = Run {
        ctx: &inv.ctx,
        check: &inv.cx,
        tools: &tools,
    };
    let report = lock(&run, &inv.args);
    finish(inv, report, out)
}

/// One run of `forge_lock`: the change, the check, the project's tools.
pub(crate) struct Run<'a> {
    pub ctx: &'a BuiltinCtx,
    pub check: &'a CheckCtx,
    pub tools: &'a dyn BuiltinTools,
}

impl Run<'_> {
    fn root(&self) -> &Path {
        &self.ctx.root
    }

    fn path(&self, p: &str) -> PathBuf {
        self.ctx.root.join(p)
    }

    fn exists(&self, p: &str) -> bool {
        self.path(p).is_file()
    }

    fn read(&self, p: &str) -> Option<String> {
        std::fs::read(self.path(p))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn base_path(&self, p: &str) -> Option<PathBuf> {
        let b = self.ctx.base.as_ref()?.join(p);
        b.is_file().then_some(b)
    }

    fn base(&self, p: &str) -> Option<String> {
        self.base_path(p)
            .and_then(|b| std::fs::read(b).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// `--all`: no change to compare.
    fn all(&self) -> bool {
        self.check.mode == RunMode::All || self.ctx.scope == Scope::All
    }

    fn changed(&self) -> &[String] {
        &self.ctx.changed
    }

    fn existing(&self) -> Vec<String> {
        self.changed()
            .iter()
            .filter(|p| self.exists(p))
            .cloned()
            .collect()
    }

    fn finding(&self, message: impl Into<String>) -> Finding {
        Finding::error(self.ctx.rule.clone(), message)
    }

    fn note(&self, kind: NoteKind, text: impl Into<String>) -> Note {
        let n = Note::new(kind, text);
        if self.ctx.rule.is_empty() {
            n
        } else {
            n.for_rule(self.ctx.rule.clone())
        }
    }

    fn only_note(&self, kind: NoteKind, text: impl Into<String>) -> Report {
        Report {
            findings: vec![],
            notes: vec![self.note(kind, text)],
        }
    }
}

/// A package manager's lock (builtin data `lock`, by tool: `packs/python/uv/builtins/lock.yaml`,
/// `packs/typescript/npm/builtins/lock.yaml`, …): the files it may be, the manifest it is
/// derived from, and the command that writes it (for the agent and the person).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    #[serde(skip)]
    pub tool: String,
    /// Its possible names, the one the tool reads first where several exist.
    pub files: Vec<String>,
    /// The name the tool creates.
    pub default: String,
    pub manifest: String,
    pub command: String,
    /// What `forge_lock` alone reads of it: the rank its lock is looked for in, the install
    /// that updates it, the rule that keeps it in sync (and so steps in for this one).
    #[serde(default)]
    pub rank: u32,
    #[serde(default)]
    pub install: Option<String>,
    #[serde(default)]
    pub kept_by: Option<String>,
    /// How it runs a package's command (`npx`), which texts name as `{lock[js.pm].exec}`.
    #[serde(default)]
    pub exec: Option<String>,
}

/// The lock of `tool`, from the builtin data `lock`; Err: a note's text.
pub(crate) fn of(run: &Run<'_>, tool: &str) -> Result<Lock, String> {
    match forge_packs::builtin_data::entry::<Lock>("lock", tool, Some(run.root()))? {
        Some(mut l) => {
            l.tool = tool.to_owned();
            Ok(l)
        }
        None => Err(format!(
            "forge_lock: no lock of {tool:?} in the builtin data (builtins/lock.yaml)"
        )),
    }
}

/// `forge_lock <tool>`: the tool's lock matches its manifest, kept so as [`keep`] says;
/// `forge_lock`: [`changed_lines`].
fn lock(run: &Run<'_>, args: &[String]) -> Report {
    let Some(tool) = args.first() else {
        return changed_lines(run);
    };
    match of(run, tool) {
        Ok(l) => keep(run, &l),
        Err(e) => run.only_note(NoteKind::ForgeFailure, e),
    }
}

/// The locks `forge_lock` alone reads (the builtin data `lock`'s entries with a `rank`), by
/// rank.
fn ranked_locks(run: &Run<'_>) -> Vec<Lock> {
    let m: std::collections::BTreeMap<String, Lock> =
        forge_packs::builtin_data::read("lock", Some(run.root())).unwrap_or_default();
    let mut v: Vec<Lock> = m
        .into_iter()
        .filter(|(_, l)| l.rank > 0)
        .map(|(tool, mut l)| {
            l.tool = tool;
            l
        })
        .collect();
    v.sort_by_key(|l| l.rank);
    v
}

/// A manifest (a ranked lock's `manifest`: package.json) whose dependencies changed since the
/// base needs a lock file whose changed lines name each changed dependency, when the project has
/// a lock of it (next to it or at the root, the first by rank). A lock its package manager's sync
/// check keeps (its `kept_by`, when active: `forge_lock <tool>`) is left to that check. Installed
/// dependencies (the role `installed-dependencies`) are not the project's manifests. Each
/// finding is a line, and one line says what to run.
fn changed_lines(run: &Run<'_>) -> Report {
    use super::{manifest_sections, package_deps};
    let mut r = Report::default();
    let root = run.root();
    let mut commands: Vec<String> = Vec::new();
    let all_locks = ranked_locks(run);
    for f in run.existing() {
        let name = f.rsplit('/').next().unwrap_or(&f);
        let locks: Vec<&Lock> = all_locks.iter().filter(|l| l.manifest == name).collect();
        if locks.is_empty()
            || run
                .check
                .roles
                .matches(crate::scope::INSTALLED_DEPENDENCIES, &f)
        {
            continue;
        }
        let sections = manifest_sections(root, name);
        let dir = std::path::Path::new(&f)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut lock = None;
        'found: for pl in locks {
            for l in &pl.files {
                let near = if dir.is_empty() {
                    l.to_string()
                } else {
                    format!("{dir}/{l}")
                };
                if run.exists(&near) {
                    lock = Some((near, pl));
                    break 'found;
                }
                if run.exists(l) {
                    lock = Some((l.to_string(), pl));
                    break 'found;
                }
            }
        }
        let Some((lock, pl)) = lock else { continue };
        if pl
            .kept_by
            .as_ref()
            .is_some_and(|k| run.check.checks.contains(k))
        {
            continue;
        }
        let command = pl.install.clone().unwrap_or_default();
        let then: Vec<String> = run
            .base_path(&f)
            .map(|b| package_deps(&b, &sections))
            .unwrap_or_default();
        let now = package_deps(&run.path(&f), &sections);
        if then == now {
            continue;
        }
        let parse = |v: &[String]| -> std::collections::BTreeMap<String, (String, String)> {
            v.iter()
                .filter_map(|l| {
                    let mut p = l.splitn(3, '\t');
                    let (s, n, spec) = (p.next()?, p.next()?, p.next()?);
                    Some((format!("{s} {n}"), (n.to_string(), spec.to_string())))
                })
                .collect()
        };
        let (t, n) = (parse(&then), parse(&now));
        let diff = if run.changed().contains(&lock) {
            crate::change::diff_lines(
                &run.base(&lock).unwrap_or_default(),
                &run.read(&lock).unwrap_or_default(),
            )
            .join("\n")
        } else {
            String::new()
        };
        let mut missing = Vec::new();
        for (k, (name, spec)) in &n {
            let w = match t.get(k) {
                None => format!("{k} {spec} added"),
                Some((_, old)) if old != spec => format!("{k} {old} -> {spec}"),
                _ => continue,
            };
            if !diff.contains(name.as_str()) {
                missing.push(w);
            }
        }
        for (k, (name, _)) in &t {
            if !n.contains_key(k) && !diff.contains(name.as_str()) {
                missing.push(format!("{k} removed"));
            }
        }
        missing.sort();
        if missing.is_empty() {
            continue;
        }
        let what = missing
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        r.findings.push(run.finding(format!(
            "{f}: {what}, but {lock} has no changed line for it"
        )));
        if !commands.contains(&command) {
            commands.push(command);
        }
    }
    if !r.findings.is_empty() {
        r.findings.push(run.finding(format!(
            "Run `{}` to update the lock file; it is not edited by hand. If it cannot run here, tell the user.",
            commands.join("` or `")
        )));
    }
    r
}

/// The last non-empty line of a tool's output: its error.
fn last_line(text: &str) -> &str {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// The lock matches its manifest, and Forge keeps it so (§10.5): the lock is derived, so a stale
/// one is updated rather than reported. In the agent's turn, the update is advice; in a commit
/// (`--changed`), a refusal to commit again with the new lock; in CI (`--all`, `--since`),
/// nothing is written and a stale or missing lock is a finding. A change is never held to a lock
/// the project never had: creating it is setup, which `forge apply` offers (§3.5).
///
/// The rules run this in the `codegen` stage, after the `lint` stage's new-dependency checks
/// (`supply-chain/new-npm-dep-exists`, `new-pypi-dep-exists`): a run stops after a failing stage,
/// so a dependency name that does not exist, or is too new, is never resolved into the lock.
pub(crate) fn keep(run: &Run<'_>, l: &Lock) -> Report {
    run.check.mark_attributed();
    let mut r = Report::default();
    let root = run.root();
    let changed = |f: &str| run.changed().iter().any(|c| c == f);
    let now = l.files.iter().find(|f| run.exists(f));
    let lock = now.unwrap_or(&l.default);
    let ci = run.all() || run.check.mode == RunMode::Since;
    if !ci {
        let before = l.files.iter().any(|f| {
            if changed(f) {
                run.base_path(f).is_some()
            } else {
                run.exists(f)
            }
        });
        if now.is_none() && !before {
            return r;
        }
    } else if now.is_none() {
        r.findings.push(run.finding(format!(
            "is missing: create it with `{}` and commit it, so every install resolves the same versions.",
            l.command
        )).at(lock.clone(), None));
        return r;
    }
    match run.tools.run(root, root, &l.tool, "lock-check", &[]) {
        ToolRun::Ran(o) if o.status == 0 => return r,
        ToolRun::Ran(_) => {}
        ToolRun::Missing(why) => {
            r.notes
                .push(run.note(NoteKind::MissingTool, format!("skipped: {why}")));
            return r;
        }
        ToolRun::Unsupported(why) => {
            r.notes.push(run.note(NoteKind::NotEnforced, why));
            return r;
        }
    }
    // at the lock: the audit counts its file, an accept of the file covers it
    let stale = run
        .finding(format!(
            "does not match {}: run `{}` and commit the result.",
            l.manifest, l.command
        ))
        .at(lock.clone(), None);
    if ci {
        r.findings.push(stale);
        return r;
    }
    match run.tools.run(root, root, &l.tool, "lock", &[]) {
        ToolRun::Ran(o) if o.status == 0 => {
            let text = format!("was updated to match {}.", l.manifest);
            if run.check.mode == RunMode::Changed {
                r.findings.push(
                    run.finding(format!("{text} Add it and commit again."))
                        .at(lock.clone(), None),
                );
            } else {
                // the agent's turn: said as a sentence (advice names no path)
                r.findings.push(Finding::advice(
                    run.ctx.rule.clone(),
                    format!("{lock} {text}"),
                ));
            }
        }
        ToolRun::Ran(o) => {
            let why = last_line(&o.stderr);
            r.findings.push(run.finding(format!(
                "{} does not resolve, so {lock} cannot be updated: {}",
                l.manifest,
                if why.is_empty() {
                    last_line(&o.stdout)
                } else {
                    why
                }
            )));
        }
        ToolRun::Missing(why) => r
            .notes
            .push(run.note(NoteKind::MissingTool, format!("skipped: {why}"))),
        // this release checks the lock but cannot update it alone: the stale lock is the
        // change's to fix
        ToolRun::Unsupported(why) => {
            r.findings.push(stale);
            r.notes.push(run.note(NoteKind::NotEnforced, why));
        }
    }
    r
}
